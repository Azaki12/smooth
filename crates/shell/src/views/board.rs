//! The floating clipboard: the list under Win+V, but it stays on the screen, and folds into a bubble like the small widget.
use super::gadget::{BUBBLE, GRIP};
use super::{clips, manager};
use crate::state::*;
use crate::ui::*;
use crate::win;
use smooth_compose::{Align, Gfx, TextStyle};
use smooth_core::i18n::{plural, tr};
use smooth_core::{rect, Rect};

pub const W: f32 = 344.0;
const PAD: f32 = 14.0;
const FIND: f32 = 42.0;
const SORTS: f32 = 34.0;
const GAP: f32 = 10.0;
const FOOT: f32 = 44.0;
/// How tall the list is until somebody pulls it, and how small and how large it can be made.
const USUAL: f32 = 336.0;
pub const LIST: (f32, f32) = (140.0, 1200.0);
/// What it is tall without the list.
pub const AROUND: f32 = GRIP + FIND + GAP + SORTS + GAP + FOOT;

/// How tall what is said is there.
pub fn measure(gfx: &Gfx, st: &State) -> f32 {
    let mut h = 0.0;
    let ctx = Ctx { apps: 0, monitor: 0, w: W, h: 1000.0 };
    if let Some(n) = &st.desk.notice {
        let _ = gfx.offscreen(1, 1, 1.0, |p| h = manager::notice_tall(&Ui::new(p, st, ctx), W - 2.0 * PAD, &n.0, &n.1));
    }
    h
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if st.desk.folded {
        return (BUBBLE, BUBBLE);
    }
    (W, (AROUND + st.desk.list.unwrap_or(USUAL)).min(ctx.h - 24.0))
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
    let mut top = a.cut_top(GRIP).inset(PAD, 0.0);
    let small = tr("Make it small");
    ui.icon_button(top.cut_right(34.0).center(32.0, 32.0), g::FOLD, small, Act::Fold(true)).tip = Some(small.into());
    ui.p.icon(g::STASH, top.cut_left(18.0), 15.0, c.accent);
    top.cut_left(9.0);
    ui.text(tr("Clipboard"), top, 13.5, 600, c.text);

    let mut a = a.inset(PAD, 0.0);
    ui.field(a.cut_top(FIND), Field::Clips, tr("Search what you copied"), Some(g::SEARCH), 13.5);
    a.cut_top(GAP);
    ui.segments(a.cut_top(SORTS), &clips::sorts(st));
    a.cut_top(GAP);

    let mut foot = a.cut_bottom(FOOT);
    if st.clips.iter().any(|id| st.stash.get(*id).is_some_and(|i| !i.pinned)) {
        let clear = tr("Clear everything");
        let w = ui.p.measure(clear, 13.0, 600) + 24.0;
        ui.button(foot.cut_right(w).center(w, 30.0), None, clear, Kind::Quiet, Act::StashClear);
        foot.cut_right(8.0);
    }
    foot.cut_left(6.0);
    if !st.clips.is_empty() {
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

/// Why there is nothing in the list.
fn nothing(ui: &mut Ui, a: Rect) {
    let (st, find) = (ui.st, ui.st.draft(Field::Clips).trim());
    let off = !st.cfg.feeds.clipboard;
    let (glyph, title, sub) = match (find.is_empty(), off) {
        (false, _) => (g::SEARCH, tr("Nothing found"), find),
        (_, true) => (g::STASH, tr("What you copy is not remembered"), tr("You decide that in the settings, under Privacy")),
        _ => (g::STASH, tr("Nothing here yet"), tr("What you copy waits here for you")),
    };
    let off = off && find.is_empty();
    let w = a.w - 24.0;
    let (first, second) = (ui.p.height(title, 13.0, 600, w).ceil(), ui.p.height(sub, 12.0, 400, w).ceil().min(34.0));
    let mut r = a.center(w, 32.0 + first + 3.0 + second + if off { 44.0 } else { 0.0 });
    let icon = r.cut_top(32.0);
    ui.p.icon(glyph, rect(icon.x, icon.y, icon.w, 26.0), 22.0, ui.c.faint);
    let say = |ui: &Ui, s: &str, r: Rect, size: f32, weight: u16, color| ui.p.text(s, rect(r.x, r.y, r.w, r.h + 1.0), TextStyle { size, weight, align: Align::Center, color, wrap: true });
    say(ui, title, r.cut_top(first), 13.0, 600, ui.c.dim);
    r.cut_top(3.0);
    let at = r.cut_top(second);
    ui.p.clip(at);
    say(ui, sub, at, 12.0, 400, ui.c.faint);
    ui.p.unclip();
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
    fn it_is_as_tall_as_it_was_pulled() {
        let (gfx, _queue) = studio();
        let mut st = state();
        for list in [LIST.0, 300.0, 700.0] {
            st.desk.list = Some(list);
            assert_eq!(size(&st, SCREEN).1, AROUND + list);
            let (out, _) = seen(&gfx, &mut st);
            assert!((out.body.unwrap().0.h - list).abs() < 1.0, "{:?} instead of {list}", out.body);
        }
        st.desk.list = Some(LIST.1);
        assert_eq!(size(&st, SCREEN).1, SCREEN.h - 24.0, "never more than there is");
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
        let (gfx, _queue) = studio_abroad();
        let notice = Some((tr("It is no longer there").to_string(), tr("The file was moved or deleted").to_string(), std::time::Instant::now()));
        for l in i18n::locales() {
            i18n::set_language(l.code);
            let mut st = state();
            st.stash.push(StashKind::Text("word ".repeat(400)), st.now, None);
            st.desk.choosing = Some(true);
            for (find, sort, on, said) in [
                ("", Sort::All, true, false),
                ("", Sort::Pictures, true, true),
                ("", Sort::Files, true, false),
                ("xyzzy", Sort::All, true, true),
                ("", Sort::All, false, false),
                ("", Sort::All, false, true),
            ] {
                st.drafts.insert(Field::Clips, TextBox::new(find));
                (st.sort, st.cfg.feeds.clipboard) = (sort, on);
                st.desk.notice = notice.clone().filter(|_| said);
                if !on {
                    st.stash = Default::default();
                }
                gfx.shared.cut();
                let (out, inner) = seen(&gfx, &mut st);
                // What was copied may be longer than the row; nothing of ours may be.
                let ours: Vec<_> = gfx.shared.cut().into_iter().filter(|s| !st.stash.items.iter().any(|i| clips::title(i).contains(s.trim_end_matches('…')) || clips::title(i) == *s)).collect();
                assert!(ours.is_empty(), "{} {sort:?}: {ours:?}", l.code);
                let s = size(&st, SCREEN);
                for (spots, w, h) in [(&out.spots, s.0, s.1), (&inner.spots, W - 2.0 * PAD, out.body.map_or(0.0, |b| b.1))] {
                    for s in spots {
                        assert!(s.r.x >= 0.0 && s.r.right() <= w + 0.01 && s.r.bottom() <= h + 0.01, "{} {}: {:?}", l.code, s.label, s.r);
                    }
                }
                assert_eq!(count(&out, |a| matches!(a, Act::Open(What::Settings(Page::Privacy)))), usize::from(!on), "{}", l.code);
            }
        }
    }
}
