//! The icons on the desktop stay where somebody put them.
//!
//! Explorer has an arrangement of its own for every number of rows that fit on the desktop. When the taskbar goes or the bar takes
//! its strip, that number may change, and Explorer changes to another arrangement: an old one, or the same with icons thrown to
//! the far side. So the places are read before the space changes, and once it has, every icon that jumped goes back to its own.
//! One whose place is gone stays where Explorer put it, until there is room again.
use crate::taskbar::{ask, explorer_bars};
use crate::{util, vault};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The label of what one copy leaves for whoever puts the icons back after it has ended.
pub const NOTE: &str = "icons.json";
/// After that many seconds somebody may have moved icons since.
const FRESH: i64 = 30;

/// Where an icon is: on the screen that begins there, so far from the corner of the space that is free on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Place {
    on: (i32, i32),
    at: (i32, i32),
}
type Places = BTreeMap<String, Place>;

/// A screen and the space that is free on it: `left, top, right, bottom`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Screen {
    all: (i32, i32, i32, i32),
    free: (i32, i32, i32, i32),
}
impl Screen {
    fn corner(&self) -> (i32, i32) {
        (self.all.0, self.all.1)
    }
}

/// What the desktop looks like.
struct Desk {
    icons: Places,
    screens: Vec<Screen>,
    /// The distance from one icon to the next, and how large one is.
    cell: (i32, i32),
    size: i32,
}

#[derive(Default)]
struct Kept {
    /// Where the icons belong.
    home: Places,
    /// Where they were after they were last put back. Whatever is elsewhere by now was moved by somebody.
    left: Places,
    /// The screens before the space changed, until the icons are put back.
    before: Option<Vec<Screen>>,
}
static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

#[derive(Default, Serialize, Deserialize)]
struct Note {
    at: i64,
    home: Places,
    screens: Vec<Screen>,
}

fn place(screens: &[Screen], p: (i32, i32)) -> Option<Place> {
    let s = screens.iter().find(|s| p.0 >= s.all.0 && p.0 < s.all.2 && p.1 >= s.all.1 && p.1 < s.all.3)?;
    Some(Place { on: s.corner(), at: (p.0 - s.free.0, p.1 - s.free.1) })
}
/// Rows move by some pixels when the free space changes. That is no other place.
fn same(a: Place, b: Place, cell: (i32, i32)) -> bool {
    a.on == b.on && (a.at.0 - b.at.0).abs() * 2 < cell.0 && (a.at.1 - b.at.1).abs() * 2 < cell.1
}
fn same_screens(a: &[Screen], b: &[Screen]) -> bool {
    a.iter().map(|s| s.all).eq(b.iter().map(|s| s.all))
}
/// Where the icons belong, now that they are found at `now`: at home, unless somebody has moved them since they were left.
fn homes(kept: &Kept, now: &Desk) -> Places {
    let of = |(k, p): (&String, &Place)| {
        let untouched = kept.left.get(k).is_some_and(|l| same(*l, *p, now.cell));
        (k.clone(), kept.home.get(k).filter(|_| untouched).copied().unwrap_or(*p))
    };
    now.icons.iter().map(of).collect()
}
/// Which icons have to go where on the whole desktop, so that all that fit are at home.
fn moves(home: &Places, now: &Desk) -> Vec<(String, (i32, i32))> {
    let to = |(k, h): (&String, &Place)| {
        let is = now.icons.get(k)?;
        let s = now.screens.iter().find(|s| s.corner() == h.on)?;
        // An icon stands in the middle of its cell, but at the top of it.
        let (right, bottom) = (h.at.0 + (now.cell.0 + now.size) / 2, h.at.1 + now.cell.1);
        let fits = right <= s.free.2 - s.free.0 && bottom <= s.free.3 - s.free.1;
        (fits && !same(*h, *is, now.cell)).then(|| (k.clone(), (s.free.0 + h.at.0, s.free.1 + h.at.1)))
    };
    home.iter().filter_map(to).collect()
}

/// The list of icons Explorer shows on the desktop.
fn view() -> Result<IFolderView2> {
    // Windows would start Explorer to answer, or wait for it.
    if explorer_bars().is_empty() {
        return Err(E_FAIL.into());
    }
    unsafe {
        let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let mut h = 0;
        let desktop = all.FindWindowSW(&VARIANT::from(CSIDL_DESKTOP as i32), &VARIANT::default(), SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        browser.QueryActiveShellView()?.cast()
    }
}
/// An icon as Explorer names it to others. Freed when dropped.
struct Id(*mut ITEMIDLIST);
impl Drop for Id {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0 as _)) };
    }
}
impl Id {
    /// Its address. The rest of what is in there changes with the file.
    fn name(&self) -> Result<String> {
        unsafe {
            let s = SHGetNameFromIDList(self.0, SIGDN_DESKTOPABSOLUTEPARSING)?;
            let name = s.to_string();
            CoTaskMemFree(Some(s.0 as _));
            Ok(name?)
        }
    }
}
fn ids(v: &IFolderView2) -> Result<Vec<(String, Id)>> {
    let n = unsafe { v.ItemCount(SVGIO_ALLVIEW)? };
    (0..n)
        .map(|i| {
            let id = Id(unsafe { v.Item(i)? });
            Ok((id.name()?, id))
        })
        .collect()
}
/// The list counts from the corner of all screens together.
fn corner() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN)) }
}
fn screens() -> Vec<Screen> {
    let of = |m: util::Monitor| {
        let all = (m.x, m.y, m.x + m.w, m.y + m.h);
        Screen { all, free: crate::taskbar::work_area(m.id).unwrap_or(all) }
    };
    util::monitors().into_iter().map(of).collect()
}
/// `None` if there is nothing to look after: no desktop yet, no icons, or Explorer lines them up by itself.
fn look(v: &IFolderView2) -> Option<Desk> {
    unsafe {
        if v.GetCurrentFolderFlags().ok()? & FWF_AUTOARRANGE.0 as u32 != 0 {
            return None;
        }
        let (mut mode, mut size, mut cell) = (FOLDERVIEWMODE::default(), 0, POINT::default());
        v.GetViewModeAndIconSize(&mut mode, &mut size).ok()?;
        v.GetSpacing(&mut cell).ok()?;
        let (screens, zero) = (screens(), corner());
        let mut icons = Places::new();
        for (name, id) in ids(v).ok()? {
            let p = v.GetItemPosition(id.0).ok()?;
            if let Some(p) = place(&screens, (p.x + zero.0, p.y + zero.1)) {
                icons.insert(name, p);
            }
        }
        (!icons.is_empty() && cell.x > 0 && cell.y > 0).then_some(Desk { icons, screens, cell: (cell.x, cell.y), size })
    }
}
fn put(v: &IFolderView2, to: &[(String, (i32, i32))]) -> Result<()> {
    let zero = corner();
    let to: BTreeMap<&str, (i32, i32)> = to.iter().map(|(k, p)| (k.as_str(), *p)).collect();
    let all = ids(v)?;
    let (ids, at): (Vec<_>, Vec<_>) = all.iter().filter_map(|(k, id)| to.get(k.as_str()).map(|p| (id.0 as *const ITEMIDLIST, POINT { x: p.0 - zero.0, y: p.1 - zero.1 }))).unzip();
    // All at once, or one would find its place still taken by another.
    unsafe { v.SelectAndPositionItems(ids.len() as u32, ids.as_ptr(), Some(at.as_ptr()), (SVSI_POSITIONITEM.0 | SVSI_NOTAKEFOCUS.0) as u32) }
}

/// The space on the desktop is about to change. Only on the thread that asks Explorer, right before it does.
pub(crate) fn hold() {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    // Several things change one after the other, and in between nothing is where it belongs.
    if kept.as_ref().is_some_and(|k| k.before.is_some()) {
        return;
    }
    let Some(now) = view().ok().and_then(|v| look(&v)) else { return };
    let home = match take_note(&now.screens) {
        Some(n) => n,
        None => homes(kept.as_ref().unwrap_or(&Kept::default()), &now),
    };
    *kept = Some(Kept { home, left: now.icons, before: Some(now.screens) });
}
/// What the copy before this one has left, which has just changed the space itself.
fn take_note(now: &[Screen]) -> Option<Places> {
    let v = vault::own();
    if !v.exists(NOTE) {
        return None;
    }
    let n: Note = v.load(NOTE).unwrap_or_default();
    v.remove(NOTE);
    usable(n, now, util::now())
}
fn usable(n: Note, now: &[Screen], at: i64) -> Option<Places> {
    ((0..=FRESH).contains(&(at - n.at)) && same_screens(&n.screens, now)).then_some(n.home)
}

/// Remember where the icons are, for `settle`.
pub fn remember() {
    ask(hold);
}
/// Put back what has jumped. For when Explorer has had the time to arrange everything for the new space.
pub fn settle() {
    ask(|| {
        let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(k) = kept.as_mut() else { return };
        let Some(before) = k.before.take() else { return };
        let Ok(v) = view() else { return };
        let Some(now) = look(&v) else { return };
        if !same_screens(&before, &now.screens) {
            // Other screens: Explorer knows better what belongs on them.
            *kept = None;
            return;
        }
        // The space is what it was, so whatever is elsewhere was moved by somebody.
        if before == now.screens && k.left.iter().all(|(n, p)| k.home.get(n).is_none_or(|h| same(*h, *p, now.cell))) {
            return;
        }
        let to = moves(&k.home, &now);
        if !to.is_empty() {
            let _ = put(&v, &to);
        }
        if let Some(d) = look(&v) {
            k.left = d.icons;
        }
    });
}
/// This copy is about to end, and the space changes with it. Whoever comes next puts the icons back.
pub fn leave() {
    ask(|| {
        hold();
        let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(Kept { home, before: Some(screens), .. }) = kept.as_mut() {
            let _ = vault::own().save(NOTE, &Note { at: util::now(), home: home.clone(), screens: screens.clone() });
        }
    });
}
/// The screens or Explorer are new, and what was known about the icons is worth nothing any more.
pub fn forget() {
    ask(|| *KEPT.lock().unwrap_or_else(PoisonError::into_inner) = None);
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: (i32, i32) = (76, 82);
    /// Two screens as they often are: the second one to the left of the first and higher.
    fn two(first: (i32, i32, i32, i32)) -> Vec<Screen> {
        vec![Screen { all: (0, 0, 1920, 1080), free: first }, Screen { all: (-1920, -724, 0, 356), free: (-1920, -724, 0, 356) }]
    }
    fn desk(first: (i32, i32, i32, i32), icons: &[(&str, (i32, i32))]) -> Desk {
        let screens = two(first);
        let icons = icons.iter().map(|(k, p)| (k.to_string(), place(&screens, *p).unwrap())).collect();
        Desk { icons, screens, cell: CELL, size: 32 }
    }
    const TASKBAR: (i32, i32, i32, i32) = (0, 0, 1920, 1032);
    const BOTH: (i32, i32, i32, i32) = (0, 0, 1920, 974);

    #[test]
    fn icons_that_jumped_go_back_and_those_without_a_place_wait_for_it() {
        let before = desk(TASKBAR, &[("top", (22, 2)), ("mid", (706, 84)), ("low", (22, 904)), ("bin", (1846, 904)), ("other", (-1898, -722))]);
        let home = homes(&Kept::default(), &before);
        // As it was on a real desktop: less rows, and Explorer throws icons to the right.
        let after = desk(BOTH, &[("top", (22, 2)), ("mid", (1846, 86)), ("low", (1770, 747)), ("bin", (1846, 747)), ("other", (-1898, -722))]);
        assert_eq!(moves(&home, &after), [("mid".into(), (706, 84))]);
        // Room again, and nobody has touched them: all go home.
        let kept = Kept { home, left: desk(BOTH, &[("top", (22, 2)), ("mid", (706, 85)), ("low", (1770, 747)), ("bin", (1846, 747)), ("other", (-1898, -722))]).icons, before: None };
        let still = desk(BOTH, &[("top", (22, 2)), ("mid", (706, 85)), ("low", (1770, 747)), ("bin", (1846, 747)), ("other", (-1898, -722))]);
        let home = homes(&kept, &still);
        let free = desk((0, 0, 1920, 1080), &[("top", (22, 2)), ("mid", (706, 84)), ("low", (1770, 740)), ("bin", (1846, 740)), ("other", (-1898, -722))]);
        assert_eq!(moves(&home, &free), [("bin".into(), (1846, 904)), ("low".into(), (22, 904))]);
    }
    #[test]
    fn what_somebody_moved_in_the_meantime_stays_there() {
        let first = desk(TASKBAR, &[("a", (22, 2)), ("b", (22, 904))]);
        let kept = Kept { home: first.icons.clone(), left: first.icons, before: None };
        let now = desk(TASKBAR, &[("a", (782, 330)), ("b", (22, 904)), ("new", (98, 2))]);
        let home = homes(&kept, &now);
        assert_eq!(home["a"].at, (782, 330));
        assert_eq!(home["b"].at, (22, 904));
        assert!(moves(&home, &now).is_empty(), "all are at home");
    }
    #[test]
    fn a_bar_at_the_top_or_the_left_takes_the_whole_arrangement_along() {
        let home = homes(&Kept::default(), &desk(TASKBAR, &[("a", (22, 2)), ("b", (22, 84))]));
        // Both moved down with the corner: nothing to do.
        assert!(moves(&home, &desk((0, 58, 1920, 1080), &[("a", (22, 60)), ("b", (22, 142))])).is_empty());
        // Thrown about: to where they were, seen from the new corner.
        assert_eq!(moves(&home, &desk((72, 0, 1920, 1080), &[("a", (94, 2)), ("b", (1842, 2))])), [("b".into(), (94, 84))]);
    }
    #[test]
    fn some_pixels_are_no_other_place() {
        let home = homes(&Kept::default(), &desk(TASKBAR, &[("low", (22, 904))]));
        assert!(moves(&home, &desk((0, 0, 1920, 1022), &[("low", (22, 915))])).is_empty(), "the rows are a little further apart");
    }
    #[test]
    fn icons_that_are_gone_or_on_a_screen_that_is_gone_are_left_out() {
        let home = homes(&Kept::default(), &desk(TASKBAR, &[("a", (22, 2)), ("far", (-1898, -722))]));
        let mut now = desk(BOTH, &[("far", (98, 2))]);
        now.screens.truncate(1);
        assert!(moves(&home, &now).is_empty());
    }
    #[test]
    fn a_note_counts_only_right_after_it_was_written_and_for_the_same_screens() {
        let home = desk(TASKBAR, &[("a", (22, 2))]).icons;
        let note = |at| Note { at, home: home.clone(), screens: two(TASKBAR) };
        assert_eq!(usable(note(100), &two(BOTH), 103), Some(home.clone()), "the free space may be another one");
        assert_eq!(usable(note(100), &two(BOTH), 100 + FRESH + 1), None);
        assert_eq!(usable(note(100), &two(BOTH), 90), None, "somebody has set the clock");
        assert_eq!(usable(note(100), &two(BOTH)[..1], 103), None);
        let text = serde_json::to_string(&note(7)).unwrap();
        assert_eq!(serde_json::from_str::<Note>(&text).unwrap().home, home);
    }

    /// Moves the icons of the real desktop, and back. Not while anybody uses it.
    #[test]
    #[ignore]
    fn on_the_real_desktop() {
        use crate::taskbar::{finish, Strip};
        use std::time::Duration;
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let see = || look(&view().unwrap()).unwrap();
        let away = |first: &Desk, now: &Desk| first.icons.iter().filter(|(k, p)| now.icons.get(*k).is_some_and(|n| !same(**p, *n, now.cell))).count();
        let rest = |ms| {
            assert!(finish(Duration::from_secs(5)));
            // The window of the strip lives on this thread, and Explorer writes to it.
            let since = std::time::Instant::now();
            while since.elapsed() < Duration::from_millis(ms) {
                unsafe {
                    let mut m = MSG::default();
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&m);
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let first = see();
        let h = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, w!("Static"), None, WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap() };
        let m = util::monitors().into_iter().find(|m| m.primary).unwrap();
        let take = || {
            // The taskbar of Windows and the bar at the same time.
            let strip = Strip::new(h.0 as isize, WM_APP + 9);
            strip.set(&m, smooth_core::config::Edge::Bottom, 106);
            strip
        };
        // Give Explorer another arrangement for the smaller space, as it has one after some use.
        let strip = take();
        rest(1500);
        let v = view().unwrap();
        let far: Vec<_> = first.icons.keys().take(8).enumerate().map(|(i, k)| (k.clone(), (m.x + m.w - 226 + i as i32 % 2 * first.cell.0, m.y + 166 + i as i32 / 2 * first.cell.1))).collect();
        put(&v, &far).unwrap();
        rest(500);
        drop(strip);
        rest(1500);
        put(&v, &moves(&first.icons, &see())).unwrap();
        forget();
        rest(500);
        assert_eq!(away(&first, &see()), 0);

        // One copy ends and the next one goes on with what it has left.
        leave();
        rest(0);
        assert!(vault::own().exists(NOTE));
        forget();
        let strip = take();
        rest(1800);
        assert!(!vault::own().exists(NOTE));
        let thrown = away(&first, &see());
        settle();
        rest(700);
        let now = see();
        let less = away(&first, &now);
        let open = moves(&first.icons, &now).len();
        drop(strip);
        rest(1800);
        settle();
        rest(700);
        let last = away(&first, &see());
        println!("{} icons: {thrown} jumped, {less} after putting back, {open} of them could be at home, {last} in the end", first.icons.len());
        assert!(thrown >= 8 && less < thrown);
        assert_eq!((open, last), (0, 0));
    }
}
