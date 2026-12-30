//! The floating clipboard: what is under Win+V, but it stays on the screen, and folds into a bubble like the small widget.
//! Pulled narrower, it is only the list.
use super::gadget::{BUBBLE, GRIP};
use super::{clips, manager};
use crate::state::*;
use crate::ui::*;
use crate::win;
use smooth_compose::{Align, Gfx, TextStyle};
use smooth_core::i18n::{plural, tr};
use smooth_core::{rect, Rect};

/// As it comes, it has the size of the panel.
const USUAL: (f32, f32) = (800.0, GRIP + clips::INSIDE + WIDE_PAD);
pub const WIDE: (f32, f32) = (300.0, 1200.0);
pub const TALL: (f32, f32) = (280.0, 1400.0);
/// From here on there is room for a closer look beside the list.
const TWO: f32 = 680.0;
const WIDE_PAD: f32 = 18.0;
const PAD: f32 = 14.0;
const FIND: f32 = 42.0;
const SORTS: f32 = 34.0;
const GAP: f32 = 10.0;
const FOOT: f32 = 44.0;

/// How wide and how tall it is.
pub fn shape(st: &State) -> (f32, f32) {
    st.desk.board.unwrap_or(USUAL)
}
/// Whether this is the floating clipboard, with a closer look beside the list.
pub fn wide(st: &State) -> bool {
    st.desk.choosing.is_some() && shape(st).0 >= TWO
}
/// The width between its margins.
pub fn inner(st: &State) -> f32 {
    shape(st).0 - 2.0 * if wide(st) { WIDE_PAD } else { PAD }
}

/// How tall what is said is there.
pub fn measure(gfx: &Gfx, st: &State) -> f32 {
    let mut h = 0.0;
    let ctx = Ctx { apps: 0, monitor: 0, w: shape(st).0, h: 1000.0 };
    if let Some(n) = &st.desk.notice {
        let _ = gfx.offscreen(1, 1, 1.0, |p| h = manager::notice_tall(&Ui::new(p, st, ctx), inner(st), &n.0, &n.1));
    }
    h
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if st.desk.folded {
        return (BUBBLE, BUBBLE);
    }
    let s = shape(st);
    (s.0.min(ctx.w - 24.0), s.1.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    if st.desk.folded {
        ui.p.icon(g::STASH, a, 22.0, c.accent);
        let name = tr("Floating clipboard");
        let s = ui.spot(a, name, BUBBLE / 2.0, Act::Fold(false));
        s.tip = Some(name.into());
        s.alt = Act::Open(What::Menu(Menu::Floating(win::Role::Board)));
        return;
    }
    // On a small screen it may have less room than it was given.
    let two = wide(st) && a.w >= TWO;
    let pad = if two { WIDE_PAD } else { PAD };
    let mut top = a.cut_top(GRIP).inset(pad, 0.0);
    let hide = tr("Hide the clipboard");
    ui.icon_button(top.cut_right(34.0).center(32.0, 32.0), g::CLOSE, hide, super::settings::show_board(st)).tip = Some(hide.into());
    let small = tr("Make it small");
    ui.icon_button(top.cut_right(34.0).center(32.0, 32.0), g::FOLD, small, Act::Fold(true)).tip = Some(small.into());
    ui.p.icon(g::STASH, top.cut_left(18.0), 15.0, c.accent);
    top.cut_left(9.0);
    ui.text(tr("Clipboard"), top, 13.5, 600, c.text);

    let mut a = a.inset(pad, 0.0);
    if two {
        a.cut_bottom(WIDE_PAD);
        return clips::inside(ui, a, true);
    }
    ui.field(a.cut_top(FIND), Field::Clips, tr("Search what you copied"), Some(g::SEARCH), 13.5);
    a.cut_top(GAP);
    clips::pick(ui, a.cut_top(SORTS));
    a.cut_top(GAP);

    let mut foot = a.cut_bottom(FOOT);
    if clips::clears(st) {
        let clear = tr("Clear everything");
        let w = ui.p.measure(clear, 13.0, 600) + 24.0;
        ui.button(foot.cut_right(w).center(w, 30.0), None, clear, Kind::Quiet, Act::StashClear);
        foot.cut_right(8.0);
    } else if st.sort == smooth_core::stash::Sort::Snippets && !st.clips.is_empty() {
        let new = tr("New snippet");
        let w = ui.p.measure(new, 13.0, 600) + 46.0;
        ui.button(foot.cut_right(w).center(w, 30.0), Some(g::ADD), new, Kind::Quiet, Act::Open(What::Snippet(0)));
        foot.cut_right(8.0);
    }
    foot.cut_left(6.0);
    if st.desk.fresh > 0 {
        ui.text(&fresh(st), foot, 11.5, 600, c.accent);
    } else if let Some(t) = code(st) {
        ui.text(t, foot, 11.5, 600, c.accent);
    } else if !st.clips.is_empty() {
        ui.text(&plural(st.clips.len() as u64, "item", "items"), foot, 11.5, 400, c.faint);
    }

    if let Some((title, body, _)) = &st.desk.notice {
        let r = a.cut_bottom(st.desk.notice_tall.min(a.h / 2.0));
        a.cut_bottom(GAP);
        manager::notice(ui, r, title, body);
    }
    if st.clips.is_empty() {
        return nothing(ui, a);
    }
    ui.out.body = Some((a, clips::tall(st, a.w)));
}

/// How much has been copied that comes into the list when the pointer has left it.
pub fn fresh(st: &State) -> String {
    plural(st.desk.fresh as u64, "new item", "new items")
}
/// Where the login code is that has just come, for as long as somebody may look for it. It never leaves the bar.
pub fn code(st: &State) -> Option<&'static str> {
    const FRESH: i64 = 600;
    let since = st.now - smooth_platform::util::to_local(st.desk.code?);
    (since < FRESH).then(|| if st.cfg.general.clips_key { tr("New login code: Win+V") } else { tr("New login code: on the bar") })
}

/// Why there is nothing in the list.
fn nothing(ui: &mut Ui, a: Rect) {
    let (st, find) = (ui.st, ui.st.draft(Field::Clips).trim());
    let snippets = st.sort == smooth_core::stash::Sort::Snippets && find.is_empty();
    let off = !st.cfg.feeds.clipboard && !snippets;
    let (glyph, title, sub) = match (find.is_empty(), off) {
        (false, _) => (g::SEARCH, tr("Nothing found"), find),
        _ if snippets => (g::EDIT, clips::no_snippets().0, clips::no_snippets().1),
        (_, true) => (g::STASH, tr("What you copy is not remembered"), tr("You decide that in the settings, under Privacy")),
        _ => (g::STASH, tr("Nothing here yet"), tr("What you copy waits here for you")),
    };
    let off = off && find.is_empty();
    let w = a.w - 24.0;
    let (first, second) = (ui.p.height(title, 13.0, 600, w).ceil(), ui.p.height(sub, 12.0, 400, w).ceil().min(34.0));
    let mut r = a.center(w, 32.0 + first + 3.0 + second + if off || snippets { 44.0 } else { 0.0 });
    let icon = r.cut_top(32.0);
    ui.p.icon(glyph, rect(icon.x, icon.y, icon.w, 26.0), 22.0, ui.c.faint);
    let say = |ui: &Ui, s: &str, r: Rect, size: f32, weight: u16, color| ui.p.text(s, rect(r.x, r.y, r.w, r.h + 1.0), TextStyle { size, weight, align: Align::Center, color, wrap: true });
    say(ui, title, r.cut_top(first), 13.0, 600, ui.c.dim);
    r.cut_top(3.0);
    let at = r.cut_top(second);
    ui.p.clip(at);
    say(ui, sub, at, 12.0, 400, ui.c.faint);
    ui.p.unclip();
    if snippets {
        clips::first_snippet(ui, r.cx(), r.bottom() - 32.0, r.w);
    }
    if off {
        let open = tr("Open settings");
        let w = (ui.p.measure(open, 13.0, 600) + 34.0).min(r.w);
        ui.button(rect(r.cx() - w / 2.0, r.bottom() - 32.0, w, 32.0), None, open, Kind::Normal, Act::Open(What::Settings(Page::Privacy)));
    }
}

pub fn body(ui: &mut Ui) {
    clips::body(ui);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{demo, stage_board, studio, studio_abroad};
    use smooth_core::edit::TextBox;
    use smooth_core::i18n;
    use smooth_core::stash::{Sort, StashKind};

    /// Too narrow for more than the list.
    const LIST: (f32, f32) = (344.0, 524.0);
    const SCREEN: Ctx = Ctx { apps: 0, monitor: 1, w: 1920.0, h: 1080.0 };
    fn state() -> State {
        let mut st = demo(true, None, None);
        stage_board(&mut st);
        st
    }
    fn seen(gfx: &Gfx, st: &mut State) -> (Out, Out) {
        st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
        st.desk.notice_tall = measure(gfx, st);
        let s = size(st, SCREEN);
        let (mut out, mut inner) = (Out::default(), Out::default());
        gfx.offscreen(s.0 as u32, s.1 as u32, 1.0, |q| {
            let mut ui = Ui::new(q, st, SCREEN);
            draw(&mut ui);
            out = ui.out;
            if let Some((r, h)) = out.body {
                q.inner(rect(r.x, r.y, r.w, h), |q| {
                    let mut ui = Ui::new(q, st, SCREEN);
                    body(&mut ui);
                    inner = ui.out;
                });
            }
        })
        .unwrap();
        (out, inner)
    }
    fn count(o: &Out, f: impl Fn(&Act) -> bool) -> usize {
        o.spots.iter().filter(|s| f(&s.act)).count()
    }

    #[test]
    fn a_click_pastes_and_the_rest_is_there_for_whoever_points_at_it() {
        let (gfx, _queue) = studio();
        let mut st = state();
        st.desk.board = Some(LIST);
        let (_, inner) = seen(&gfx, &mut st);
        assert_eq!(count(&inner, |a| matches!(a, Act::Paste(_))), st.clips.len());
        assert_eq!(count(&inner, |a| matches!(a, Act::StashDelete(_))), 0, "nobody is choosing");
        st.desk.choosing = Some(true);
        st.selected = 1;
        let (_, inner) = seen(&gfx, &mut st);
        let id = st.clips[1];
        for a in [Act::StashDelete(id), Act::StashPin(id), Act::StashCopy(id)] {
            assert_eq!(count(&inner, |b| *b == a), 1, "{a:?}");
        }
    }
    #[test]
    fn the_text_in_a_picture_is_a_click_away_in_every_look() {
        let (gfx, _queue) = studio();
        for board in [None, Some(LIST), Some((WIDE.0, TALL.0))] {
            for sort in [Sort::All, Sort::Pictures] {
                let mut st = state();
                (st.desk.board, st.desk.choosing, st.sort) = (board, Some(true), sort);
                seen(&gfx, &mut st);
                st.selected = st.clips.iter().position(|id| st.stash.get(*id).unwrap().is_image()).unwrap();
                let (out, inner) = seen(&gfx, &mut st);
                assert_eq!(count(&inner, |a| matches!(a, Act::Words(_))), 1, "{board:?} {sort:?}");
                let s = inner.spots.iter().find(|s| matches!(s.act, Act::Words(_))).unwrap();
                assert!(matches!(&s.alt, Act::AllWords(_)), "the other button takes everything at once");
                let closer = board.is_none() && sort == Sort::All;
                assert_eq!(count(&out, |a| matches!(a, Act::Words(_))), usize::from(closer));
            }
        }
    }
    #[test]
    fn a_login_code_is_told_about_but_not_shown() {
        let _english = crate::render::english();
        let mut st = state();
        assert_eq!(code(&st), None);
        let now = smooth_platform::util::now();
        (st.now, st.desk.code) = (smooth_platform::util::to_local(now), Some(now - 60));
        assert_eq!(code(&st), Some("New login code: Win+V"));
        st.cfg.general.clips_key = false;
        assert_eq!(code(&st), Some("New login code: on the bar"));
        st.desk.code = Some(now - 3600);
        assert_eq!(code(&st), None, "it is worthless by now");
    }
    #[test]
    fn it_folds_into_a_bubble_and_back() {
        let (gfx, _queue) = studio();
        let mut st = state();
        assert_eq!(count(&seen(&gfx, &mut st).0, |a| *a == Act::Fold(true)), 1);
        st.desk.folded = true;
        assert_eq!(size(&st, SCREEN), (BUBBLE, BUBBLE));
        let (out, _) = seen(&gfx, &mut st);
        assert_eq!(out.spots.iter().map(|s| s.act.clone()).collect::<Vec<_>>(), [Act::Fold(false)], "nothing of what was copied");
    }
    #[test]
    fn it_looks_like_the_panel_until_it_is_pulled_narrow() {
        let (gfx, _queue) = studio();
        let mut st = state();
        let id = st.clips[st.selected];
        assert_eq!(size(&st, SCREEN).0, clips::size(SCREEN).0);
        // Beside the list there is a closer look, whether somebody chooses or not.
        assert_eq!(count(&seen(&gfx, &mut st).0, |a| *a == Act::Paste(id)), 1);
        st.desk.board = Some((TWO - 1.0, 500.0));
        assert_eq!(count(&seen(&gfx, &mut st).0, |a| *a == Act::Paste(id)), 0);
        for (w, h) in [(WIDE.0, TALL.0), (WIDE.0, 900.0), (TWO, TALL.0), (WIDE.1, 700.0)] {
            st.desk.board = Some((w, h));
            assert_eq!(size(&st, SCREEN), (w, h));
            let (list, _) = seen(&gfx, &mut st).0.body.unwrap();
            assert!(list.h > 80.0 && list.w > 200.0, "{w} × {h}: {list:?}");
        }
        st.desk.board = Some(TALL).map(|t| (WIDE.1, t.1));
        assert_eq!(size(&st, SCREEN).1, SCREEN.h - 24.0, "never more than there is");
        let small = Ctx { w: 640.0, h: 480.0, ..SCREEN };
        assert_eq!(size(&st, small), (616.0, 456.0));
    }
    #[test]
    fn it_can_be_put_away_and_the_panel_can_become_it() {
        let (gfx, _queue) = studio();
        let mut st = state();
        for board in [None, Some(LIST)] {
            st.desk.board = board;
            let (out, _) = seen(&gfx, &mut st);
            assert_eq!(out.spots.iter().filter(|s| s.label == tr("Hide the clipboard")).count(), 1);
            assert_eq!(count(&out, |a| *a == Act::StashFloat), 0, "it is that already");
        }
        st.desk = Default::default();
        let mut out = Out::default();
        let s = clips::size(SCREEN);
        gfx.offscreen(s.0 as u32, s.1 as u32, 1.0, |q| {
            let mut ui = Ui::new(q, &st, SCREEN);
            clips::draw(&mut ui);
            out = ui.out;
        })
        .unwrap();
        assert_eq!(count(&out, |a| *a == Act::StashFloat), 1);
    }
    #[test]
    fn what_is_kept_for_good_cannot_be_cleared() {
        let (gfx, _queue) = studio();
        let mut st = state();
        assert_eq!(count(&seen(&gfx, &mut st).0, |a| *a == Act::StashClear), 1);
        st.stash.items.iter_mut().for_each(|i| i.pinned = true);
        assert_eq!(count(&seen(&gfx, &mut st).0, |a| *a == Act::StashClear), 0);
    }
    #[test]
    fn everything_fits_in_every_language() {
        fits_in_every_language([None, Some((TWO, 420.0))]);
    }
    #[test]
    fn everything_fits_when_there_is_only_the_list() {
        fits_in_every_language([Some(LIST), Some((WIDE.0, TALL.0))]);
    }
    fn fits_in_every_language(shapes: [Option<(f32, f32)>; 2]) {
        let (gfx, _queue) = studio_abroad();
        let notice = Some((tr("It is no longer there").to_string(), tr("The file was moved or deleted").to_string(), std::time::Instant::now()));
        for l in i18n::locales() {
            i18n::set_language(l.code);
            let mut st = state();
            st.stash.push(StashKind::Text("word ".repeat(400)), st.now, None);
            st.desk.choosing = Some(true);
            let looks = [
                ("", Sort::All, true, false),
                ("", Sort::Pictures, true, true),
                ("", Sort::Files, true, false),
                ("xyzzy", Sort::All, true, true),
                ("", Sort::All, false, false),
                ("", Sort::All, false, true),
            ];
            for (shape, (find, sort, on, said)) in shapes.into_iter().flat_map(|s| looks.map(|l| (s, l))) {
                st.desk.board = shape;
                st.field = (!said).then_some(Field::Clips);
                st.drafts.insert(Field::Clips, TextBox::new(find));
                (st.sort, st.cfg.feeds.clipboard) = (sort, on);
                st.desk.notice = notice.clone().filter(|_| said);
                if !on {
                    st.stash = Default::default();
                }
                gfx.shared.cut();
                let (out, inner) = seen(&gfx, &mut st);
                // What was copied may be longer than its place; nothing of ours may be.
                let theirs = |s: &str| st.stash.items.iter().any(|i| clips::title(i).contains(s.trim_end_matches('…')) || matches!(&i.kind, StashKind::Text(t) if t.contains(s.trim())));
                let ours: Vec<_> = gfx.shared.cut().into_iter().filter(|s| !theirs(s)).collect();
                assert!(ours.is_empty(), "{} {shape:?} {sort:?}: {ours:?}", l.code);
                let s = size(&st, SCREEN);
                for (spots, w, h) in [(&out.spots, s.0, s.1), (&inner.spots, out.body.map_or(0.0, |b| b.0.w), out.body.map_or(0.0, |b| b.1))] {
                    for s in spots {
                        assert!(s.r.x >= 0.0 && s.r.right() <= w + 0.01 && s.r.bottom() <= h + 0.01, "{} {}: {:?}", l.code, s.label, s.r);
                    }
                }
                assert_eq!(count(&out, |a| matches!(a, Act::Open(What::Settings(Page::Privacy)))), usize::from(!on), "{}", l.code);
            }
        }
    }
}
