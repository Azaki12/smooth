//! Hiding the Windows taskbar, and always being able to bring it back.
//!
//! Before anything is hidden the original state is written down. As long as that note exists the taskbar is ours to
//! restore: on exit, by the guard process, or on the next start. If the note is lost, a taskbar nobody can see is enough.
use crate::{banners, icons, vault};
use smooth_core::config::Edge;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The label of the note.
pub const NOTE: &str = "taskbar.txt";

/// Explorer's taskbars. The tray host of this app has the same class name and must not be touched.
pub fn explorer_bars() -> Vec<HWND> {
    let mut out = vec![];
    unsafe {
        for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
            let mut after = None;
            while let Ok(h) = FindWindowExW(None, after, class, None) {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                if pid != GetCurrentProcessId() && crate::util::process_path(pid).is_some_and(|p| p.to_lowercase().ends_with("\\explorer.exe")) {
                    out.push(h);
                }
                after = Some(h);
            }
        }
    }
    out
}

// Commands of Explorer's taskbar. Microsoft does not document the numbers. The official ways look for the first taskbar and may find
// ours, or end in a message that no program can open this.
const RUN: usize = 401;
const SHOW_DESKTOP: usize = 407;

fn command(bar: HWND, id: usize) -> bool {
    unsafe { PostMessageW(Some(bar), WM_COMMAND, WPARAM(id), LPARAM(0)).is_ok() }
}
/// Hide all windows, or bring back those that were hidden. Explorer keeps track of them.
pub fn toggle_desktop() -> bool {
    explorer_bars().first().is_some_and(|b| command(*b, SHOW_DESKTOP))
}
/// Open the window that runs a command, and bring it to the front. Waits for it, so not for the interface.
pub fn run_dialog() -> bool {
    let Some(bar) = explorer_bars().first().copied() else { return false };
    let mut explorer = 0;
    unsafe { GetWindowThreadProcessId(bar, Some(&mut explorer)) };
    let dialogs = || {
        let (mut out, mut after) = (vec![], None);
        while let Ok(h) = unsafe { FindWindowExW(None, after, w!("#32770"), None) } {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            if pid == explorer && unsafe { IsWindowVisible(h) }.as_bool() {
                out.push(h);
            }
            after = Some(h);
        }
        out
    };
    let before = dialogs();
    if !command(bar, RUN) {
        return false;
    }
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(20));
        if let Some(h) = dialogs().into_iter().find(|h| !before.contains(h)) {
            crate::util::foreground(h);
            return true;
        }
    }
    false
}

fn data(h: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: h, ..Default::default() }
}
fn set_state(state: u32) {
    if let Some(h) = explorer_bars().first() {
        let mut d = data(*h);
        d.lParam = LPARAM(state as isize);
        unsafe { SHAppBarMessage(ABM_SETSTATE, &mut d) };
    }
}

/// Whoever asks Explorer for something waits for its answer, and on some computers that takes very long. So a thread
/// of its own does the asking, one thing after the other, and the interface never stands still for it.
pub(crate) fn ask(what: impl FnOnce() + Send + 'static) {
    type Job = Box<dyn FnOnce() + Send>;
    static ASKER: OnceLock<Sender<Job>> = OnceLock::new();
    let asker = ASKER.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        crate::util::thread("taskbar", move || rx.into_iter().for_each(|job| job()));
        tx
    });
    let _ = asker.send(Box::new(what));
}
/// Wait until all that was asked so far is done, but not for longer than that.
pub fn finish(time: Duration) -> bool {
    let (tx, rx) = channel();
    ask(move || {
        let _ = tx.send(());
    });
    let since = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(5)) {
            Ok(()) => return true,
            Err(RecvTimeoutError::Timeout) if since.elapsed() < time => unsafe {
                // Explorer may be waiting for one of our windows itself. This lets them answer, and nothing else.
                let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
            },
            Err(_) => return false,
        }
    }
}

/// How the taskbar was before this copy hid it.
static KEPT: AtomicU32 = AtomicU32::new(NOTHING);
const NOTHING: u32 = u32::MAX;
/// It is being given back, so nobody may hide it again.
static RETURNED: AtomicBool = AtomicBool::new(false);

/// Two copies with a folder each do not know each other's notes. What the taskbar was like before the first of them is also
/// written on the taskbar itself, or the second would take the work of the first for the wish of the user.
const WAS: PCWSTR = w!("SmoothWas");
fn written_on(bar: HWND) -> Option<u32> {
    let v = unsafe { GetPropW(bar, WAS) }.0 as usize;
    v.checked_sub(1).map(|s| s as u32).filter(|s| *s <= ABS_AUTOHIDE | ABS_ALWAYSONTOP)
}
fn write_on(bar: HWND, state: Option<u32>) {
    unsafe {
        let _ = match state {
            Some(s) => SetPropW(bar, WAS, Some(HANDLE((s as usize + 1) as _))),
            None => RemovePropW(bar, WAS).map(drop),
        };
    }
}

pub fn hidden() -> bool {
    vault::own().exists(NOTE)
}
pub fn hide() {
    ask(|| {
        let bar = explorer_bars().first().copied();
        let now = || unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data(HWND::default())) } as u32;
        let state = (!hidden()).then(|| bar.and_then(written_on).or(kept()).unwrap_or_else(now));
        if let Some(s) = state {
            if vault::own().write(NOTE, s.to_string().as_bytes()).is_err() {
                return;
            }
            KEPT.store(s, SeqCst);
        }
        label();
        RETURNED.store(false, SeqCst);
        icons::hold();
        // Out of sight first: that needs no answer.
        cover();
        set_state(ABS_AUTOHIDE);
        cover();
    });
}
fn kept() -> Option<u32> {
    Some(KEPT.load(SeqCst)).filter(|k| *k != NOTHING)
}
fn label() {
    let state = vault::own().text(NOTE).ok().flatten().and_then(|n| n.trim().parse().ok());
    if let (Some(b), Some(s)) = (explorer_bars().first(), state) {
        write_on(*b, Some(s));
    }
}
/// Hide what Explorer has shown again.
pub fn cover() {
    if RETURNED.load(SeqCst) || !hidden() {
        return;
    }
    for h in explorer_bars() {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                // Not waiting: if Explorer hangs, the bar must not hang with it.
                let _ = ShowWindowAsync(h, SW_HIDE);
            }
        }
    }
}
/// What to do about it, for the copy that stands in for the taskbar.
#[derive(Debug, PartialEq)]
enum Tend {
    Nothing,
    /// Explorer has shown it.
    Cover,
    /// Somebody else has given it back, with everything that was written down about it. The guard of an earlier copy may do that when
    /// this one has just begun.
    Hide,
}
fn tend(returned: bool, seen: bool, note: bool) -> Tend {
    match (returned, seen, note) {
        (true, ..) | (_, false, _) => Tend::Nothing,
        (_, _, true) => Tend::Cover,
        (_, _, false) => Tend::Hide,
    }
}
/// To be asked now and then: nobody tells about everything that brings the taskbar back, and a hidden one that only waits for the
/// pointer comes up between the parts of the bar.
pub fn keep() {
    let returned = RETURNED.load(SeqCst);
    let seen = !returned && explorer_bars().iter().any(|h| unsafe { IsWindowVisible(*h).as_bool() });
    match tend(returned, seen, !seen || hidden()) {
        Tend::Nothing => {}
        Tend::Cover => cover(),
        Tend::Hide => hide(),
    }
}
/// After Explorer restarted: its new taskbar knows nothing of the old one.
pub fn cover_again() {
    cover();
    ask(|| {
        if !RETURNED.load(SeqCst) && hidden() {
            icons::hold();
            label();
            set_state(ABS_AUTOHIDE);
            cover();
        }
    });
}
/// Put everything back, without waiting for Explorer longer than that. The guard does what is not done by then.
pub fn give_back(time: Duration) {
    ask(|| {
        if hidden() {
            icons::hold();
        }
        restore();
    });
    if !time.is_zero() {
        finish(time);
    }
}
/// The state to give the taskbar back in, or `None` if it was never taken. `note`: what was written down about it, which may
/// make no sense any more. `kept`: what this very copy remembers. `gone`: it cannot be seen, and nobody else can have done that.
fn wanted(note: Option<&str>, kept: Option<u32>, gone: bool) -> Option<u32> {
    let said = note.and_then(|n| n.trim().parse().ok()).filter(|s| *s <= ABS_AUTOHIDE | ABS_ALWAYSONTOP);
    said.or(kept).or((note.is_some() || gone).then_some(ABS_ALWAYSONTOP))
}
/// Put everything back. Safe to call at any time, from any process, but it waits for Explorer.
pub fn restore() {
    put_back(false);
}
/// The same, and a taskbar that is hidden comes back even if nothing is written down about it. For when nobody can be
/// hiding it on purpose any more. That goes for the banners of notifications too.
pub fn restore_anyway() {
    banners::reveal();
    put_back(true);
}
fn put_back(anyway: bool) {
    let note = hidden().then(|| vault::own().text(NOTE).ok().flatten().unwrap_or_default());
    let bars = explorer_bars();
    let gone = anyway && bars.iter().any(|h| unsafe { !IsWindowVisible(*h).as_bool() });
    let Some(state) = wanted(note.as_deref(), kept(), gone) else { return };
    if bars.is_empty() {
        // Explorer is not running; it will start with a visible taskbar and the note stays for later.
        return;
    }
    RETURNED.store(true, SeqCst);
    let show = || {
        for h in &bars {
            unsafe {
                let _ = ShowWindowAsync(*h, SW_SHOWNA);
            }
        }
    };
    show();
    set_state(state);
    write_on(bars[0], None);
    // Not before Explorer has answered. If it never does, there still is something for the guard to go by.
    vault::own().remove(NOTE);
    KEPT.store(NOTHING, SeqCst);
    // Another copy that is still running may have hidden it in the meantime.
    show();
}

/// A taskbar that hides itself can come back stuck in view, until the pointer passes over it.
/// Called once things have calmed down after `restore`.
pub fn settle() {
    let stuck = || unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        explorer_bars().into_iter().any(|h| {
            let mut r = RECT::default();
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let ok = IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok() && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool();
            let s = m.rcMonitor;
            let inside = (r.right.min(s.right) - r.left.max(s.left)).max(0) * (r.bottom.min(s.bottom) - r.top.max(s.top)).max(0);
            // In use, or meant to be there: not stuck.
            ok && inside * 2 > (r.right - r.left) * (r.bottom - r.top) && !PtInRect(&r, p).as_bool()
        })
    };
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data(HWND::default())) } as u32;
    if state & ABS_AUTOHIDE != 0 && !hidden() && stuck() {
        set_state(ABS_ALWAYSONTOP);
        set_state(state);
    }
}

/// The screen-edge rectangle a strip reserves on `m`.
pub fn strip_rect(m: &crate::util::Monitor, edge: Edge, thick: i32) -> RECT {
    let t = thick.max(0);
    let all = RECT { left: m.x, top: m.y, right: m.x + m.w, bottom: m.y + m.h };
    match edge {
        Edge::Bottom => RECT { top: all.bottom - t, ..all },
        Edge::Top => RECT { bottom: all.top + t, ..all },
        Edge::Left => RECT { right: all.left + t, ..all },
        Edge::Right => RECT { left: all.right - t, ..all },
    }
}

/// Whether `work` (`left, top, right, bottom`) still overlaps the reserved edge strip.
pub fn strip_uncovered(work: (i32, i32, i32, i32), m: &crate::util::Monitor, edge: Edge, thick: i32) -> bool {
    let strip = strip_rect(m, edge, thick);
    thick > 0
        && match edge {
            Edge::Bottom => work.3 > strip.top,
            Edge::Top => work.1 < strip.bottom,
            Edge::Left => work.0 < strip.right,
            Edge::Right => work.2 > strip.left,
        }
}

/// Current work area of `monitor` as `(left, top, right, bottom)`.
pub fn work_area(monitor: isize) -> Option<(i32, i32, i32, i32)> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(HMONITOR(monitor as _), &mut info).as_bool() }.then(|| {
        let r = info.rcWork;
        (r.left, r.top, r.right, r.bottom)
    })
}

/// Reserves a strip along the screen edge, so maximised windows do not go under the bar.
pub struct Strip {
    hwnd: isize,
}
impl Strip {
    pub fn new(hwnd: isize, message: u32) -> Strip {
        ask(move || {
            let mut d = data(crate::util::hwnd(hwnd));
            d.uCallbackMessage = message;
            unsafe { SHAppBarMessage(ABM_NEW, &mut d) };
        });
        Strip { hwnd }
    }
    pub fn set(&self, m: &crate::util::Monitor, edge: Edge, thick: i32) {
        let rc = strip_rect(m, edge, thick);
        let edge = match edge {
            Edge::Bottom => ABE_BOTTOM,
            Edge::Top => ABE_TOP,
            Edge::Left => ABE_LEFT,
            Edge::Right => ABE_RIGHT,
        };
        let hwnd = self.hwnd;
        ask(move || {
            let mut d = data(crate::util::hwnd(hwnd));
            d.uEdge = edge;
            d.rc = rc;
            icons::hold();
            // No ABM_QUERYPOS: the bar's place is fixed, only the reservation matters.
            unsafe { SHAppBarMessage(ABM_SETPOS, &mut d) };
        });
    }
}
impl Drop for Strip {
    fn drop(&mut self) {
        let h = self.hwnd;
        ask(move || {
            icons::hold();
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(crate::util::hwnd(h))) };
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_copy_learns_how_it_was_before_the_first() {
        unsafe {
            let h = CreateWindowExW(Default::default(), w!("STATIC"), None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).unwrap();
            assert_eq!(written_on(h), None);
            for s in [0, ABS_AUTOHIDE, ABS_ALWAYSONTOP] {
                write_on(h, Some(s));
                assert_eq!(written_on(h), Some(s));
            }
            write_on(h, None);
            assert_eq!(written_on(h), None);
            let _ = DestroyWindow(h);
        }
    }
    #[test]
    fn it_stays_away_while_this_copy_stands_in_for_it() {
        assert_eq!(tend(false, true, true), Tend::Cover);
        assert_eq!(tend(false, true, false), Tend::Hide, "an earlier guard took the note along");
        assert_eq!([tend(false, false, true), tend(false, false, false)], [Tend::Nothing, Tend::Nothing]);
        assert_eq!([tend(true, true, true), tend(true, true, false)], [Tend::Nothing, Tend::Nothing], "this copy has given it back itself");
    }
    #[test]
    fn it_comes_back_whatever_happened_to_the_note() {
        assert_eq!(wanted(Some("1"), None, false), Some(1));
        assert_eq!(wanted(Some("1 \n"), Some(0), true), Some(1), "what was written down counts first");
        assert_eq!(wanted(Some("\u{fffd}"), Some(1), true), Some(1));
        assert_eq!(wanted(Some(""), None, true), Some(ABS_ALWAYSONTOP), "a note there was, so it is ours to give back");
        assert_eq!(wanted(None, Some(1), true), Some(1));
        assert_eq!(wanted(None, None, true), Some(ABS_ALWAYSONTOP), "better a taskbar that stays than none");
        assert_eq!(wanted(None, None, false), None, "it was never hidden, so how it is set is none of our business");
    }

    #[test]
    #[ignore = "shows the real desktop twice, run with Smooth replacing the taskbar"]
    fn show_desktop_minimizes_and_restores_a_window() {
        unsafe {
            let h = CreateWindowExW(WS_EX_APPWINDOW, w!("STATIC"), w!("Smooth test"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 80, 80, 240, 100, None, None, None, None).unwrap();
            let settle = || {
                let until = Instant::now() + Duration::from_millis(800);
                while Instant::now() < until {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            };
            settle();
            for minimized in [true, false] {
                assert!(toggle_desktop());
                settle();
                assert_eq!(IsIconic(h).as_bool(), minimized);
            }
            DestroyWindow(h).unwrap();
        }
    }

    #[test]
    fn strip_rect_and_work_area_check_top_and_bottom() {
        let m = crate::util::Monitor { id: 1, name: String::new(), x: -1920, y: 120, w: 1920, h: 1200, scale: 1.0, primary: false };
        let bottom = strip_rect(&m, Edge::Bottom, 60);
        assert_eq!((bottom.left, bottom.top, bottom.right, bottom.bottom), (-1920, 1260, 0, 1320));
        let top = strip_rect(&m, Edge::Top, 60);
        assert_eq!((top.left, top.top, top.right, top.bottom), (-1920, 120, 0, 180));

        // Full monitor work area leaves the strip uncovered.
        assert!(strip_uncovered((-1920, 120, 0, 1320), &m, Edge::Bottom, 60));
        assert!(strip_uncovered((-1920, 120, 0, 1320), &m, Edge::Top, 60));
        // Exact reservation or extra space reserved by another bar is covered.
        assert!(!strip_uncovered((-1920, 120, 0, 1260), &m, Edge::Bottom, 60));
        assert!(!strip_uncovered((-1920, 120, 0, 1200), &m, Edge::Bottom, 60));
        assert!(!strip_uncovered((-1920, 180, 0, 1320), &m, Edge::Top, 60));
        assert!(!strip_uncovered((-1920, 220, 0, 1320), &m, Edge::Top, 60));
        assert!(!strip_uncovered((-1920, 120, 0, 1320), &m, Edge::Bottom, 0));
        let sides = [Edge::Left, Edge::Right].map(|e| strip_rect(&m, e, 60));
        assert_eq!(sides.map(|r| (r.left, r.top, r.right, r.bottom)), [(-1920, 120, -1860, 1320), (-60, 120, 0, 1320)]);
        assert!([Edge::Left, Edge::Right].iter().all(|e| strip_uncovered((-1920, 120, 0, 1320), &m, *e, 60)));
        assert!(!strip_uncovered((-1860, 120, 0, 1320), &m, Edge::Left, 60) && !strip_uncovered((-1920, 120, -60, 1320), &m, Edge::Right, 60));
    }
    #[test]
    #[ignore = "opens a window of Windows for a moment"]
    fn the_run_window_comes_to_the_front() {
        assert!(run_dialog());
        std::thread::sleep(Duration::from_millis(200));
        unsafe {
            let h = GetForegroundWindow();
            let mut name = [0; 20];
            let n = GetClassNameW(h, &mut name) as usize;
            assert_eq!(String::from_utf16_lossy(&name[..n]), "#32770");
            PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
        }
    }
    #[test]
    fn nobody_waits_for_an_explorer_that_does_not_answer() {
        let (tx, rx) = channel::<()>();
        let (done, order) = channel();
        let first = done.clone();
        ask(move || {
            let _ = rx.recv();
            let _ = first.send(1);
        });
        ask(move || {
            let _ = done.send(2);
        });
        assert!(!finish(Duration::from_millis(30)), "it is still busy, and we go on");
        drop(tx);
        assert!(finish(Duration::from_secs(5)));
        assert_eq!(order.iter().collect::<Vec<_>>(), [1, 2]);
    }
}
