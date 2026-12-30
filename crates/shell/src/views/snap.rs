//! Small pictures of the screen, to drop a window on the part of it where it should go.
use crate::ui::*;
use smooth_compose::Align;
use smooth_core::i18n::tr;
use smooth_core::snap::splits;
use smooth_core::{rect, Rect};

const PAD: f32 = 16.0;
const GAP: f32 = 14.0;
const SAY: f32 = 24.0;
/// The longer side of a picture.
const LONG: f32 = 104.0;

fn picture(ctx: Ctx) -> (f32, f32) {
    let (w, h) = (ctx.w.max(1.0), ctx.h.max(1.0));
    let short = |a: f32, b: f32| (LONG * a / b).clamp(LONG * 0.45, LONG).round();
    if h > w {
        (short(w, h), LONG)
    } else {
        (LONG, short(h, w))
    }
}
pub fn size(ctx: Ctx) -> (f32, f32) {
    let (w, h) = picture(ctx);
    (2.0 * PAD + 4.0 * w + 3.0 * GAP, 2.0 * PAD + SAY + h)
}
/// Every part, with the picture it is in, and its place on the panel.
fn parts(ctx: Ctx) -> Vec<((u8, u8), Rect)> {
    let (w, h) = picture(ctx);
    let mut all = vec![];
    for (n, s) in splits(ctx.h > ctx.w).iter().enumerate() {
        let x = PAD + n as f32 * (w + GAP);
        for (i, p) in s.iter().enumerate() {
            all.push(((n as u8, i as u8), rect(x + p.x * w, PAD + SAY + p.y * h, p.w * w, p.h * h)));
        }
    }
    all
}
/// The part at a point of the panel.
pub fn at(ctx: Ctx, x: f32, y: f32) -> Option<(u8, u8)> {
    parts(ctx).into_iter().find(|p| p.1.contains(x, y)).map(|p| p.0)
}
/// Which part of the screen that is.
pub fn part(ctx: Ctx, (n, i): (u8, u8)) -> Option<Rect> {
    splits(ctx.h > ctx.w).get(n as usize)?.get(i as usize).copied()
}
pub fn draw(ui: &mut Ui, on: Option<(u8, u8)>) {
    let c = ui.c;
    let a = ui.p.area();
    let say = rect(a.x + PAD, a.y + PAD - 5.0, a.w - 2.0 * PAD, 20.0);
    ui.p.text(tr("Drop it on a part of the screen"), say, smooth_compose::TextStyle { size: 12.5, weight: 600, align: Align::Center, color: c.dim, wrap: false });
    for (id, r) in parts(ui.ctx) {
        let r = r.inset(1.5, 1.5);
        let lit = on == Some(id);
        ui.p.fill(r, 5.0, if lit { c.accent } else { c.raised });
        if !lit {
            ui.p.stroke(r, 5.0, 1.0, c.line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{demo, studio_abroad};
    use smooth_core::i18n;

    #[test]
    fn every_part_can_be_hit_and_between_the_pictures_is_none() {
        for (w, h) in [(1920.0, 1080.0), (1080.0, 1920.0), (3440.0, 1440.0)] {
            let ctx = Ctx { apps: 0, monitor: 1, w, h };
            let all = parts(ctx);
            assert_eq!(all.len(), 2 + 3 + 2 + 4);
            let s = size(ctx);
            for (id, r) in all {
                assert!(r.x >= PAD && r.right() <= s.0 - PAD + 0.01 && r.bottom() <= s.1 - PAD + 0.01 && r.w.min(r.h) > 14.0, "{r:?}");
                assert_eq!(at(ctx, r.cx(), r.cy()), Some(id));
                assert!(part(ctx, id).is_some());
            }
            assert_eq!(at(ctx, PAD + picture(ctx).0 + GAP / 2.0, s.1 / 2.0), None);
            assert_eq!((at(ctx, s.0 / 2.0, 4.0), part(ctx, (4, 0)), part(ctx, (0, 2))), (None, None, None));
        }
    }
    #[test]
    fn it_fits_in_every_language() {
        let (gfx, _queue) = studio_abroad();
        for (l, (w, h)) in i18n::locales().iter().flat_map(|l| [(l, (1920.0, 1080.0)), (l, (1080.0, 1920.0))]) {
            i18n::set_language(l.code);
            let (st, ctx) = (demo(true, None, None), Ctx { apps: 0, monitor: 1, w, h });
            let s = size(ctx);
            gfx.shared.cut();
            gfx.offscreen(s.0 as u32, s.1 as u32, 1.0, |q| draw(&mut Ui::new(q, &st, ctx), Some((1, 1)))).unwrap();
            assert_eq!(gfx.shared.cut(), Vec::<String>::new(), "{}", l.code);
        }
    }
}
