//! Parts of a screen for windows: halves, thirds and quarters. A screen that stands upright is divided from top to bottom.
use crate::{rect, Rect};

/// One way of dividing a screen, in parts of it.
pub type Split = Vec<Rect>;

pub fn splits(upright: bool) -> [Split; 4] {
    let along = |parts: &[f32]| -> Split {
        let mut at = 0.0;
        let next = |w: &f32| {
            let x = at;
            at += w;
            if upright {
                rect(0.0, x, 1.0, *w)
            } else {
                rect(x, 0.0, *w, 1.0)
            }
        };
        parts.iter().map(next).collect()
    };
    const T: f32 = 1.0 / 3.0;
    let quarters = [(0.0, 0.0), (0.5, 0.0), (0.0, 0.5), (0.5, 0.5)].map(|(x, y)| rect(x, y, 0.5, 0.5)).to_vec();
    [along(&[0.5, 0.5]), along(&[T, T, T]), along(&[2.0 * T, T]), quarters]
}
/// That part of `area`, in whole pixels. Parts next to each other meet without a gap.
pub fn part(area: Rect, p: Rect) -> Rect {
    let at = |from: f32, all: f32, part: f32| (from + all * part).round();
    let (x, y) = (at(area.x, area.w, p.x), at(area.y, area.h, p.y));
    rect(x, y, at(area.x, area.w, p.x + p.w) - x, at(area.y, area.h, p.y + p.h) - y)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_parts_fill_the_screen_and_do_not_overlap() {
        for (area, upright) in [(rect(-1366.0, 40.0, 1366.0, 728.0), false), (rect(0.0, 0.0, 1080.0, 1871.0), true)] {
            for s in splits(upright) {
                let all: Vec<Rect> = s.iter().map(|p| part(area, *p)).collect();
                assert_eq!(all.iter().map(|r| r.w * r.h).sum::<f32>(), area.w * area.h, "{all:?}");
                assert_eq!((all[0].x, all[0].y), (area.x, area.y));
                let last = all.last().unwrap();
                assert_eq!((last.right(), last.bottom()), (area.right(), area.bottom()));
                assert!(all.windows(2).all(|w| w[0].right() == w[1].x || w[0].bottom() == w[1].y || w[1].x == area.x), "{all:?}");
            }
        }
        assert_eq!(splits(true)[0][1], rect(0.0, 0.5, 1.0, 0.5));
    }
}
