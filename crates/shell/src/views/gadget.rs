//! The small widget: whether Smooth runs, a search through everything that can be set or done, and what is changed most.
use super::manager;
use super::settings::{self, list, searching, tall, List};
use super::welcome::mark;
use crate::state::*;
use crate::ui::*;
use smooth_compose::Gfx;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

pub const W: f32 = 344.0;
/// Folded, it is a bubble of this size.
pub const BUBBLE: f32 = 58.0;
/// By this part of it, from the top, it can be dragged.
pub const GRIP: f32 = 48.0;
const PAD: f32 = 14.0;
const FIND: f32 = 42.0;
const TILES: f32 = 62.0;
const BUTTONS: f32 = 36.0;
const GAP: f32 = 10.0;
/// The list scrolls when it is longer, unless the widget was pulled to another size.
const MOST: f32 = 340.0;
/// How small and how large it can be made, and its list.
pub const ZOOM: (f32, f32) = (0.6, 1.6);
pub const LIST: (f32, f32) = (56.0, 900.0);

fn notice(st: &State) -> f32 {
    st.desk.notice.as_ref().map_or(0.0, |_| GAP + st.desk.notice_tall)
}
fn rows(l: &mut List) {
    if !searching(l.ui.st) {
        l.section(tr("Changed most"));
        let few = [tr("Theme"), tr("App icon size"), tr("Do not disturb")];
        return l.only(&few, |l| [Page::Look, Page::Apps, Page::Alerts].into_iter().for_each(|p| settings::rows(l, p)));
    }
    settings::found(l, manager::all);
}
/// How tall the list is now, and what is said below it. The size of the widget depends on it, so somebody has to ask before each
/// painting.
pub fn measure(gfx: &Gfx, st: &State) -> (f32, f32) {
    let mut h = (0.0, 0.0);
    let ctx = Ctx { apps: 0, monitor: 0, w: W, h: 1000.0 };
    let _ = gfx.offscreen(1, 1, 1.0, |p| {
        let mut ui = Ui::new(p, st, ctx);
        let said = st.desk.notice.as_ref().map_or(0.0, |n| manager::notice_tall(&ui, W - 2.0 * PAD, &n.0, &n.1));
        h = (tall(&mut ui, W - 2.0 * PAD, rows), said);
    });
    h
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if st.desk.folded {
        return (BUBBLE, BUBBLE);
    }
    (W, (around(st) + st.desk.list.unwrap_or(st.desk.tall.min(MOST))).min(ctx.h - 24.0))
}
/// What it is tall without the list.
pub fn around(st: &State) -> f32 {
    GRIP + FIND + GAP + if searching(st) { 0.0 } else { TILES } + notice(st) + GAP + BUTTONS + 8.0 + BUTTONS + PAD
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let d = &st.desk;
    let mut a = ui.p.area();
    let light = if d.running { c.good } else { c.warn };
    let state = match (d.busy, d.running) {
        (Some(_), _) => tr("One moment…"),
        (_, true) => tr("Smooth is running"),
        _ => tr("Smooth is stopped"),
    };
    if d.folded {
        mark(ui, a.center(24.0, 24.0));
        ui.p.circle(a.right() - 11.0, a.y + 11.0, 5.0, light);
        let s = ui.spot(a, tr("Open the small widget"), BUBBLE / 2.0, Act::Fold(false));
        (s.detail, s.tip) = (state.into(), Some(state.into()));
        s.alt = Act::Open(What::Menu(Menu::Floating(crate::win::Role::Widget)));
        return;
    }
    let mut top = a.cut_top(GRIP).inset(PAD, 0.0);
    let small = tr("Make it small");
    ui.icon_button(top.cut_right(34.0).center(32.0, 32.0), g::FOLD, small, Act::Fold(true)).tip = Some(small.into());
    ui.p.circle(top.x + 6.0, top.cy(), 4.0, light);
    top.cut_left(20.0);
    ui.text(state, top, 13.5, 600, c.text);

    let mut a = a.inset(PAD, 0.0);
    ui.field(a.cut_top(FIND), Field::Find, tr("Find a setting or an action"), Some(g::SEARCH), 13.5);
    a.cut_top(GAP);
    if !searching(st) {
        let tiles =
            [(g::REPAIR, tr("Taskbar back"), Act::Deed(Deed::TaskbarBack)), (g::SAVE, tr("Back up"), Act::Deed(Deed::Backup)), (g::DOWNLOAD, tr("Updates"), Act::Open(What::Manager(Pane::Updates)))];
        for ((gl, label, act), r) in tiles.into_iter().zip(a.cut_top(TILES).columns(3, 8.0)) {
            ui.p.fill(r, 14.0, c.card);
            ui.p.icon(gl, rect(r.x + 11.0, r.y + 11.0, 18.0, 18.0), 16.0, c.accent);
            ui.text(label, rect(r.x + 11.0, r.y + 34.0, r.w - 16.0, 18.0), 12.0, 600, c.text);
            ui.spot(r, label, 14.0, act);
        }
    }
    a.cut_bottom(PAD);
    let foot = a.cut_bottom(BUTTONS);
    a.cut_bottom(8.0);
    // While Smooth is stopped, to start it matters more.
    let kind = if d.running { Kind::Primary } else { Kind::Normal };
    ui.button(a.cut_bottom(BUTTONS), Some(g::WINDOW), tr("Open the manager"), kind, Act::Open(What::Manager(Pane::Overview)));
    a.cut_bottom(GAP);
    if d.busy.is_some() {
        ui.center(tr("One moment…"), foot, 13.0, 400, c.dim);
    } else if d.running {
        let all = [(g::RESTART, tr("Restart"), Deed::Restart), (g::STOP, tr("Stop"), Deed::Stop)];
        for ((gl, label, act), r) in all.into_iter().zip(foot.columns(2, 8.0)) {
            ui.button(r, Some(gl), label, Kind::Normal, Act::Deed(act));
        }
    } else {
        ui.button(foot, Some(g::PLAY), tr("Start"), Kind::Primary, Act::Deed(Deed::Start));
    }
    if let Some((title, body, _)) = &d.notice {
        let r = a.cut_bottom(notice(st) - GAP);
        a.cut_bottom(GAP);
        manager::notice(ui, r, title, body);
    }
    ui.out.body = Some((a, d.tall));
}

pub fn body(ui: &mut Ui) {
    list(ui, rows);
}

/// Whether that point of the open widget is the edge it is dragged by.
pub fn is_grip(st: &State, r: Rect, y: f32) -> bool {
    !st.desk.folded && y < r.y + GRIP
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{demo, stage_desk, studio, studio_abroad};
    use smooth_core::edit::TextBox;
    use smooth_core::i18n;

    fn state() -> State {
        let mut st = demo(true, None, None);
        stage_desk(&mut st);
        st
    }
    fn seen(gfx: &Gfx, st: &mut State, find: &str) -> (Out, Out) {
        st.drafts.insert(Field::Find, TextBox::new(find));
        (st.desk.tall, st.desk.notice_tall) = measure(gfx, st);
        let ctx = Ctx { apps: 0, monitor: 1, w: 1920.0, h: 1080.0 };
        let s = size(st, ctx);
        let (mut out, mut inner) = (Out::default(), Out::default());
        gfx.offscreen(s.0 as u32, s.1 as u32, 1.0, |q| {
            let mut ui = Ui::new(q, st, ctx);
            draw(&mut ui);
            out = ui.out;
            if let Some((r, h)) = out.body {
                q.inner(rect(r.x, r.y, r.w, h), |q| {
                    let mut ui = Ui::new(q, st, ctx);
                    body(&mut ui);
                    inner = ui.out;
                });
            }
        })
        .unwrap();
        (out, inner)
    }
    fn acts(o: &Out) -> Vec<Act> {
        o.spots.iter().map(|s| s.act.clone()).collect()
    }

    #[test]
    fn the_search_finds_by_title_explanation_and_page() {
        let (gfx, _queue) = studio();
        let mut st = state();
        let has = |st: &mut State, q: &str, f: &dyn Fn(&Act) -> bool| acts(&seen(&gfx, st, q).1).iter().any(f);
        let size = |a: &Act| matches!(a, Act::Slide(Slide::IconSize));
        assert!(has(&mut st, "ICON size", &size), "by its title, in any case");
        assert!(has(&mut st, "size icon", &size), "in any order");
        assert!(!has(&mut st, "clipboard", &size));
        // "Shows the Windows taskbar again and stops Smooth".
        assert!(has(&mut st, "stops", &|a| *a == Act::Deed(Deed::TaskbarBack)));
        // On the page about shortcuts there is the switch for the volume keys, which does not say so.
        assert!(has(&mut st, "shortcuts volume", &|a| matches!(a, Act::Set(_))));
        assert!(has(&mut st, "reset", &|a| *a == Act::Open(What::Menu(Menu::Sure(Deed::Reset)))));
        // It says so when there is nothing.
        let (out, inner) = seen(&gfx, &mut st, "xyzzy");
        assert!(inner.spots.is_empty() && out.body.unwrap().1 > 20.0);
    }
    #[test]
    fn the_search_knows_other_words_and_what_can_be_chosen() {
        let (gfx, _queue) = studio();
        let mut st = state();
        let found = |st: &mut State, q: &str| {
            let o = seen(&gfx, st, q).1;
            o.spots.iter().map(|s| format!("{} {}", s.label, s.detail)).collect::<Vec<_>>().join("|")
        };
        for (q, title) in [
            ("dark", "Theme"),
            ("dark mode", "Theme"),
            ("dark-mode", "Theme"),
            ("wi-fi", "Network"),
            ("night", "Theme"),
            ("startup", "Start with Windows"),
            ("autostart", "Start with Windows"),
            ("transparent", "Background"),
            ("export", "Back up settings"),
            ("import", "Restore settings"),
            ("ram", "Memory"),
            ("cpu", "Processor"),
            ("duckduckgo", "Search the web with"),
            ("deutsch", "Language"),
            ("larger", "Size"),
            ("thème", "Theme"),
        ] {
            assert!(found(&mut st, q).contains(title), "{q}: {}", found(&mut st, q));
        }
        // Short words begin where a word begins.
        assert!(!found(&mut st, "ram").to_lowercase().contains("program"), "{}", found(&mut st, "ram"));
    }
    #[test]
    fn other_words_are_found_in_every_language() {
        let (gfx, _queue) = studio_abroad();
        let mut st = state();
        for l in i18n::locales() {
            i18n::set_language(l.code);
            for title in ["Theme", "Start with Windows", "Back up settings", "Memory", "Disks", "Typeface"] {
                for word in i18n::also(tr(title)).split(", ") {
                    let o = seen(&gfx, &mut st, word).1;
                    assert!(o.spots.iter().any(|s| s.label.contains(tr(title)) || s.detail.contains(tr(title))), "{}: {word} → {title}", l.code);
                }
            }
        }
    }
    #[test]
    fn a_long_notice_fits_in_every_language() {
        let (gfx, _queue) = studio_abroad();
        let mut st = state();
        for l in i18n::locales() {
            i18n::set_language(l.code);
            let body = tr("It holds private addresses, such as those of your calendars. Share it with care");
            st.desk.notice = Some((tr("Restored, except for what could not be read").into(), body.into(), std::time::Instant::now()));
            gfx.shared.cut();
            let (out, _) = seen(&gfx, &mut st, "");
            assert!(gfx.shared.cut().is_empty() && out.body.unwrap().0.h > 60.0, "{}", l.code);
        }
    }
    #[test]
    fn what_it_suggests_is_there_in_every_language() {
        let (gfx, _queue) = studio_abroad();
        let mut st = state();
        for l in i18n::locales() {
            i18n::set_language(l.code);
            gfx.shared.cut();
            // „one“, “two”, «three» and 「four」: the ends alternate, whatever they look like.
            let hint = tr("Try “icon”, “theme” or “taskbar”.");
            let words: Vec<_> = hint.split(['“', '”', '„', '«', '»', '「', '」']).skip(1).step_by(2).map(str::trim).collect();
            assert_eq!(words.len(), 3, "{}: {words:?}", l.code);
            for w in words {
                assert!(!seen(&gfx, &mut st, w).1.spots.is_empty(), "{}: {w}", l.code);
            }
        }
    }
    #[test]
    fn it_is_as_tall_as_it_was_pulled() {
        let (gfx, _queue) = studio();
        let mut st = state();
        let ctx = Ctx { apps: 0, monitor: 1, w: 1920.0, h: 1080.0 };
        for find in ["", "a"] {
            st.desk.list = None;
            let _ = seen(&gfx, &mut st, find);
            for list in [LIST.0, 200.0, 500.0] {
                st.desk.list = Some(list);
                assert_eq!(size(&st, ctx).1, around(&st) + list);
                let (out, _) = seen(&gfx, &mut st, find);
                assert!((out.body.unwrap().0.h - list).abs() < 1.0, "{find}: {:?} instead of {list}", out.body);
            }
            st.desk.list = Some(LIST.1);
            assert_eq!(size(&st, ctx).1, ctx.h - 24.0, "never more than there is");
        }
    }
    #[test]
    fn the_same_thing_is_found_once() {
        let (gfx, _queue) = studio();
        let mut st = state();
        for (q, d) in [("back up settings", Deed::Backup), ("bring my taskbar", Deed::TaskbarBack)] {
            assert_eq!(acts(&seen(&gfx, &mut st, q).1).iter().filter(|a| **a == Act::Deed(d)).count(), 1, "{q}");
        }
    }
    #[test]
    fn what_is_changed_most_is_there_without_a_search() {
        let (gfx, _queue) = studio_abroad();
        let mut st = state();
        for l in i18n::locales() {
            i18n::set_language(l.code);
            gfx.shared.cut();
            let (out, inner) = seen(&gfx, &mut st, "");
            assert_eq!(inner.spots.len(), 3 + 1 + 1, "{}: the theme, the size of the icons, do not disturb", l.code);
            assert!(acts(&out).contains(&Act::Deed(Deed::Backup)));
            let cut = gfx.shared.cut();
            assert!(cut.is_empty(), "{}: {cut:?}", l.code);
        }
    }
    #[test]
    fn everything_that_can_be_found_fits_in_every_language() {
        let (gfx, _queue) = studio_abroad();
        let mut st = state();
        for l in i18n::locales() {
            i18n::set_language(l.code);
            gfx.shared.cut();
            // Everything there is has one of these somewhere.
            for q in ["a", "e", "i", "о", "а", "는", "の", "的", "。"] {
                let (out, inner) = seen(&gfx, &mut st, q);
                let (a, h) = out.body.unwrap();
                let cut = gfx.shared.cut();
                assert!(cut.is_empty(), "{}: {cut:?}", l.code);
                for s in &inner.spots {
                    assert!(s.r.x >= 0.0 && s.r.right() <= a.w + 0.01 && s.r.bottom() <= h + 0.01, "{} {}: {:?}", l.code, s.label, s.r);
                }
                for (i, x) in inner.spots.iter().enumerate() {
                    for y in &inner.spots[i + 1..] {
                        let apart = x.r.bottom() <= y.r.y + 0.01 || y.r.bottom() <= x.r.y + 0.01 || x.r.right() <= y.r.x + 0.01 || y.r.right() <= x.r.x + 0.01;
                        assert!(apart, "{}: {} and {}", l.code, x.label, y.label);
                    }
                }
            }
        }
    }
    #[test]
    fn the_manager_opens_with_a_button_that_says_so() {
        let (gfx, _queue) = studio_abroad();
        let mut st = state();
        for l in i18n::locales() {
            i18n::set_language(l.code);
            for (running, busy, find) in [(true, None, ""), (false, None, ""), (true, Some(Deed::Restart), ""), (true, None, "icon")] {
                (st.desk.running, st.desk.busy) = (running, busy);
                gfx.shared.cut();
                let (out, _) = seen(&gfx, &mut st, find);
                let all: Vec<_> = out.spots.iter().filter(|s| s.act == Act::Open(What::Manager(Pane::Overview))).collect();
                assert_eq!(all.len(), 1, "{}: once", l.code);
                assert!(all[0].r.w > W / 2.0 && all[0].label == tr("Open the manager"), "{}: {:?}", l.code, all[0].r);
                let cut = gfx.shared.cut();
                assert!(cut.is_empty(), "{}: {cut:?}", l.code);
            }
        }
    }
    #[test]
    fn it_starts_and_stops_and_nothing_happens_twice() {
        let (gfx, _queue) = studio();
        let mut st = state();
        let deeds = |st: &mut State| acts(&seen(&gfx, st, "").0).into_iter().filter(|a| matches!(a, Act::Deed(Deed::Start | Deed::Stop | Deed::Restart))).count();
        assert_eq!(deeds(&mut st), 2);
        st.desk.running = false;
        assert_eq!(deeds(&mut st), 1);
        st.desk.busy = Some(Deed::Start);
        assert_eq!(deeds(&mut st), 0);
        st.desk.folded = true;
        assert_eq!(acts(&seen(&gfx, &mut st, "").0), [Act::Fold(false)]);
    }
}
