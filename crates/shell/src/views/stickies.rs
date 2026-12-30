//! Sticky notes: cards of all colours to write on, in a window that floats like the clipboard and folds into a bubble too.
use super::gadget::{BUBBLE, GRIP};
use super::manager;
use crate::state::*;
use crate::ui::*;
use crate::win;
use smooth_compose::painter::Shared;
use smooth_compose::Gfx;
use smooth_core::color::{rgb, Color};
use smooth_core::i18n::tr;
use smooth_core::stickies::{Sticky, COLOURS};
use smooth_core::{rect, Rect};

const USUAL: (f32, f32) = (300.0, 380.0);
pub const WIDE: (f32, f32) = (220.0, 1200.0);
pub const TALL: (f32, f32) = (200.0, 1400.0);
const PAD: f32 = 12.0;
const GAP: f32 = 10.0;
/// From this width on there is one more beside it.
const CARD: f32 = 200.0;
const TEXT: f32 = 14.0;
const EDGE: f32 = 12.0;
const FOOT: f32 = 32.0;
const LEAST: f32 = 40.0;

pub fn shape(st: &State) -> (f32, f32) {
    st.desk.board.unwrap_or(USUAL)
}
/// How tall what is said is there.
pub fn measure(gfx: &Gfx, st: &State) -> f32 {
    let mut h = 0.0;
    let ctx = Ctx { apps: 0, monitor: 0, w: shape(st).0, h: 1000.0 };
    if let Some(n) = &st.desk.notice {
        let _ = gfx.offscreen(1, 1, 1.0, |p| h = manager::notice_tall(&Ui::new(p, st, ctx), shape(st).0 - 2.0 * PAD, &n.0, &n.1));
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
fn colour(s: &Sticky) -> Color {
    rgb(COLOURS[s.colour as usize % COLOURS.len()])
}
/// Where each of them is in a space that wide, and how tall all of them are. The next one goes where there is most room.
fn cards(sh: &Shared, st: &State, w: f32) -> (Vec<Rect>, f32) {
    let n = (((w + GAP) / (CARD + GAP)) as usize).max(1);
    let each = (w - GAP * (n - 1) as f32) / n as f32;
    let mut ends = vec![0.0f32; n];
    let place = |s: &Sticky| {
        let at = (0..n).min_by(|a, b| ends[*a].total_cmp(&ends[*b])).unwrap();
        let tall = lines_tall(sh, st, Field::Sticky(s.id), each - 2.0 * EDGE, TEXT).max(LEAST) + EDGE + FOOT;
        let r = rect(at as f32 * (each + GAP), ends[at], each, tall);
        ends[at] += tall + GAP;
        r
    };
    let all = st.stickies.all.iter().map(place).collect();
    (all, ends.into_iter().fold(0.0, f32::max) + 2.0)
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    if st.desk.folded {
        ui.p.icon(g::NOTE, a, 22.0, c.accent);
        let name = tr("Sticky notes");
        let s = ui.spot(a, name, BUBBLE / 2.0, Act::Fold(false));
        s.tip = Some(name.into());
        s.alt = Act::Open(What::Menu(Menu::Floating(win::Role::Notes)));
        return;
    }
    let mut top = a.cut_top(GRIP).inset(PAD, 0.0);
    let hide = tr("Hide the notes");
    let small = tr("Make it small");
    let new = tr("New note");
    for (glyph, label, act) in [(g::CLOSE, hide, super::settings::show_stickies(st)), (g::FOLD, small, Act::Fold(true)), (g::ADD, new, Act::StickyAdd)] {
        ui.icon_button(top.cut_right(34.0).center(32.0, 32.0), glyph, label, act).tip = Some(label.into());
    }
    ui.p.icon(g::NOTE, top.cut_left(18.0), 15.0, c.accent);
    top.cut_left(9.0);
    ui.text(tr("Notes"), top, 13.5, 600, c.text);

    let mut a = a.inset(PAD, 0.0);
    a.cut_bottom(PAD);
    if let Some((title, body, _)) = &st.desk.notice {
        let r = a.cut_bottom(st.desk.notice_tall.min(a.h / 2.0));
        a.cut_bottom(GAP);
        manager::notice(ui, r, title, body);
    }
    if st.stickies.can_put_back() {
        let label = tr("Put the last one back");
        let r = a.cut_bottom(32.0);
        a.cut_bottom(GAP);
        ui.button(r, Some(g::UNDO), label, Kind::Quiet, Act::StickyBack);
    }
    if st.stickies.all.is_empty() {
        let w = (ui.p.measure(new, 13.0, 600) + 60.0).min(a.w);
        let stay = Some(tr("They stay here until you throw them away")).filter(|t| ui.p.measure(t, 12.0, 400) < a.w - 40.0);
        ui.empty(rect(a.x, a.y, a.w, a.h - 40.0), g::NOTE, tr("No notes yet"), stay.unwrap_or_default());
        ui.button(rect(a.cx() - w / 2.0, a.cy() + 26.0, w, 32.0), Some(g::ADD), new, Kind::Normal, Act::StickyAdd);
        return;
    }
    let h = cards(ui.p.shared(), st, a.w).1;
    ui.out.body = Some((a, h));
}

pub fn body(ui: &mut Ui) {
    let (st, c, a) = (ui.st, ui.c, ui.p.area());
    let all = cards(ui.p.shared(), st, a.w).0;
    for (s, r) in st.stickies.all.iter().zip(all) {
        let f = Field::Sticky(s.id);
        let own = colour(s);
        ui.p.fill(r, 14.0, own.alpha(if st.field == Some(f) { 0.34 } else { 0.24 }));
        ui.p.stroke(r, 14.0, 1.0, own.alpha(0.5));
        let mut foot = rect(r.x + 6.0, r.bottom() - FOOT, r.w - 12.0, FOOT - 4.0);
        ui.edit_lines(rect(r.x + EDGE, r.y + EDGE, r.w - 2.0 * EDGE, r.h - EDGE - FOOT), f, tr("Write something"), TEXT);
        let gone = tr("Throw it away");
        let q = foot.cut_right(30.0).center(28.0, 28.0);
        ui.p.icon(g::DELETE, q, 13.0, c.dim);
        ui.spot(q, gone, 9.0, Act::StickyDelete(s.id)).tip = Some(gone.into());
        let q = foot.cut_left(30.0).center(28.0, 28.0);
        ui.p.circle(q.cx(), q.cy(), 6.0, own);
        let other = tr("Another colour");
        ui.spot(q, other, 9.0, Act::StickyColour(s.id)).tip = Some(other.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{demo, stage_stickies, studio, studio_abroad};
    use smooth_core::i18n;

    const SCREEN: Ctx = Ctx { apps: 0, monitor: 1, w: 1920.0, h: 1080.0 };
    fn seen(gfx: &Gfx, st: &mut State) -> (Out, Out) {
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
    #[test]
    fn every_note_can_be_written_coloured_and_thrown_away() {
        let (gfx, _queue) = studio();
        let mut st = demo(true, None, None);
        stage_stickies(&mut st);
        for w in [WIDE.0, USUAL.0, 460.0, WIDE.1] {
            st.desk.board = Some((w, 420.0));
            let (out, inner) = seen(&gfx, &mut st);
            let n = st.stickies.all.len();
            assert_eq!(inner.spots.len(), 3 * n);
            let (list, h) = out.body.unwrap();
            let all = cards(&gfx.shared, &st, list.w).0;
            for (i, a) in all.iter().enumerate() {
                assert!(a.x >= 0.0 && a.right() <= list.w + 0.01 && a.bottom() <= h, "{w}: {a:?}");
                assert!(all[..i].iter().all(|b| a.x >= b.right() || b.x >= a.right() || a.y >= b.bottom() || b.y >= a.bottom()), "{w}: none lies over another");
            }
            assert!(w < 460.0 || all[1].x > 0.0, "there is room for two");
        }
    }
    #[test]
    fn a_note_grows_with_what_is_written() {
        let (gfx, _queue) = studio();
        let mut st = demo(true, None, None);
        let id = st.stickies.add().unwrap();
        let tall = |st: &State| cards(&gfx.shared, st, 260.0).1;
        let empty = tall(&st);
        st.drafts.insert(Field::Sticky(id), Field::Sticky(id).with(&"one more line\n".repeat(20)));
        assert!(tall(&st) > empty + 300.0);
    }
    #[test]
    fn it_fits_in_every_language() {
        let (gfx, _queue) = studio_abroad();
        for l in i18n::locales() {
            i18n::set_language(l.code);
            let mut st = demo(true, None, None);
            for step in 0..4 {
                match step {
                    1 => stage_stickies(&mut st),
                    2 => st.stickies.throw(st.stickies.all[0].id),
                    3 => st.desk.folded = true,
                    _ => {}
                }
                for w in [WIDE.0, USUAL.0] {
                    st.desk.board = Some((w, 400.0));
                    gfx.shared.cut();
                    let (out, _) = seen(&gfx, &mut st);
                    assert_eq!(gfx.shared.cut(), Vec::<String>::new(), "{} {step}", l.code);
                    let s = size(&st, SCREEN);
                    assert!(out.spots.iter().all(|x| x.r.x >= 0.0 && x.r.right() <= s.0 && x.r.bottom() <= s.1), "{} {step}", l.code);
                }
            }
        }
    }
}
