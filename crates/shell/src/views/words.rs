//! A picture, large, to choose from what is written in it as in a document.
use crate::state::*;
use crate::ui::*;
use smooth_compose::Bitmap;
use smooth_core::color::Color;
use smooth_core::i18n::tr;
use smooth_core::written::Written;
use smooth_core::{rect, Rect};
use std::rc::Rc;

const PAD: f32 = 20.0;
const HEAD: f32 = 44.0;
const FOOT: f32 = 54.0;
/// The most it takes of a screen, and the least that has room for the line with the buttons.
const MOST: (f32, f32) = (1240.0, 940.0);
const LEAST: (f32, f32) = (640.0, 400.0);
/// Small pictures are shown larger, but not so that nothing but points is left.
const LARGER: f32 = 1.5;
/// Below this the letters of a picture cannot be read any more, so a long one is not shown whole at first.
const TINY: f32 = 0.55;
const CLOSEST: f32 = 6.0;
const STEP: f32 = 1.2;

/// What is known about the words in the picture.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Reading,
    /// Windows has no language for it.
    Unable,
    There(Written),
}
/// The picture that is open.
pub struct Reader {
    /// Answers for another one come too late.
    pub turn: u64,
    /// In its own points, once that is known.
    pub size: Option<(f32, f32)>,
    pub picture: Option<Rc<Bitmap>>,
    pub found: Found,
    /// From one word to another, by their numbers; the first one is where somebody began.
    pub chosen: Option<(usize, usize)>,
    /// How large a point of it is shown. `None`: as it opened.
    zoom: Option<f32>,
    /// What of it is at the upper left corner of the part that is seen.
    at: (f32, f32),
}

impl Reader {
    pub fn new(turn: u64, size: Option<(f32, f32)>) -> Reader {
        Reader { turn, size, picture: None, found: Found::Reading, chosen: None, zoom: None, at: (0.0, 0.0) }
    }
    pub fn words(&self) -> Option<&Written> {
        match &self.found {
            Found::There(w) if !w.is_empty() => Some(w),
            _ => None,
        }
    }
    /// What would be copied: what is chosen, or everything.
    pub fn text(&self, all: bool) -> Option<String> {
        let w = self.words()?;
        if all {
            Some(w.text())
        } else {
            self.chosen.map(|c| w.part(c))
        }
    }
    fn whole(&self, a: Rect) -> (f32, f32) {
        let (w, h) = self.size.unwrap_or((a.w, a.h));
        (a.w / w.max(1.0), a.h / h.max(1.0))
    }
    /// How large it opens: whole, if it can be read like that. A long one fills the width, and is scrolled.
    fn first(&self, a: Rect) -> f32 {
        let (x, y) = self.whole(a);
        if x.min(y) >= TINY {
            x.min(y).min(LARGER)
        } else {
            x.min(1.0)
        }
    }
    fn scale(&self, a: Rect) -> f32 {
        let (x, y) = self.whole(a);
        let first = self.first(a);
        self.zoom.map_or(first, |k| k.clamp(first.min(x.min(y)), CLOSEST))
    }
    /// Where all of the picture is, if `a` is the part of the panel it is seen through.
    pub fn place(&self, a: Rect) -> Rect {
        let k = self.scale(a);
        let (w, h) = self.size.map_or((a.w, a.h), |(w, h)| (w * k, h * k));
        let along = |from: f32, room: f32, long: f32, at: f32| if long <= room { from + (room - long) / 2.0 } else { from - (at * k).clamp(0.0, long - room) };
        rect(along(a.x, a.w, w, self.at.0), along(a.y, a.h, h, self.at.1), w, h)
    }
    /// The point of the picture that is seen there.
    pub fn point(&self, a: Rect, x: f32, y: f32) -> (f32, f32) {
        let (r, k) = (self.place(a), self.scale(a));
        ((x - r.x) / k, (y - r.y) / k)
    }
    /// Move what is seen by that much. Whether anything has moved.
    pub fn go(&mut self, a: Rect, dx: f32, dy: f32) -> bool {
        let (was, k) = (self.place(a), self.scale(a));
        // From where it really is, which is never beyond an end.
        self.at = ((a.x - was.x + dx) / k, (a.y - was.y + dy) / k);
        let now = self.place(a);
        self.at = ((a.x - now.x).max(0.0) / k, (a.y - now.y).max(0.0) / k);
        now != was
    }
    /// Larger or smaller by whole steps, while what is at that point stays there.
    pub fn zoom(&mut self, a: Rect, steps: f32, x: f32, y: f32) -> bool {
        let (was, on) = (self.scale(a), self.point(a, x, y));
        self.zoom = Some(was * STEP.powf(steps));
        let k = self.scale(a);
        self.zoom = Some(k);
        self.at = (on.0 - (x - a.x) / k, on.1 - (y - a.y) / k);
        self.go(a, 0.0, 0.0);
        k != was
    }
    pub fn unzoom(&mut self) {
        (self.zoom, self.at) = (None, (0.0, 0.0));
    }
}

/// Room for the picture as it opens, and never more than the screen has.
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let most = (MOST.0.min(ctx.w - 24.0), MOST.1.min(ctx.h - 90.0));
    let Some((r, (w, h))) = st.reader.as_ref().and_then(|r| Some((r, r.size?))) else { return most };
    let k = r.first(window(most));
    let (more_w, more_h) = (2.0 * PAD, HEAD + FOOT + 2.0 * PAD);
    ((w * k + more_w).ceil().clamp(LEAST.0.min(most.0), most.0), (h * k + more_h).ceil().clamp(LEAST.1.min(most.1), most.1))
}
/// The part of a panel of that size the picture is seen through.
pub fn window((w, h): (f32, f32)) -> Rect {
    rect(PAD, PAD + HEAD, (w - 2.0 * PAD).max(1.0), (h - 2.0 * PAD - HEAD - FOOT).max(1.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let whole = ui.p.area();
    let a = window((whole.w, whole.h));
    let mut head = rect(a.x, whole.y + PAD, a.w, HEAD - 12.0);
    ui.icon_button(head.cut_right(32.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    head.cut_right(6.0);
    for (glyph, label, larger) in [(g::ZOOM_IN, tr("Zoom in"), true), (g::ZOOM_OUT, tr("Zoom out"), false)] {
        ui.icon_button(head.cut_right(32.0).center(32.0, 32.0), glyph, label, Act::Zoom(larger)).tip = Some(format!("{label} ({})", tr("Ctrl+scroll")));
    }
    ui.text(tr("Text in the picture"), rect(head.x, head.y, head.w - 8.0, 28.0), 19.0, 600, c.text);

    ui.p.fill(a, 14.0, c.well);
    let Some(r) = &st.reader else { return };
    let at = r.place(a);
    if let Some(b) = &r.picture {
        ui.p.image_in(b, at, a, 14.0);
    }
    if let (Some(w), Some(chosen)) = (r.words(), r.chosen) {
        let k = r.scale(a);
        ui.p.clip(a);
        for m in w.marks(chosen) {
            let m = rect(at.x + m.x * k, at.y + m.y * k, m.w * k, m.h * k).inset(-2.0, -1.5);
            ui.p.fill(m, 3.0, c.accent.alpha(0.38));
        }
        ui.p.unclip();
    }
    ui.p.stroke(a, 14.0, 1.0, c.line);
    let detail = r.text(r.chosen.is_none()).unwrap_or_default();
    let s = ui.spot(a, tr("Text in the picture"), 14.0, Act::Reading);
    (s.glow, s.detail) = (None, detail);

    let mut foot = rect(a.x, a.bottom() + FOOT - 38.0, a.w, 38.0);
    let there = r.words().is_some();
    let chosen = r.text(false);
    for (label, kind, act, on) in [(tr("Copy"), Kind::Primary, Act::TakeWords(false), chosen.is_some()), (tr("Copy all"), Kind::Normal, Act::TakeWords(true), there)] {
        let w = (ui.p.measure(label, 13.0, 600) + 36.0).ceil().max(92.0);
        let at = foot.cut_right(w);
        foot.cut_right(8.0);
        if on {
            ui.button(at, None, label, kind, act);
        } else {
            ui.p.fill(at, 14.0, c.well);
            ui.center(label, at.inset(8.0, 0.0), 13.0, 600, c.faint);
        }
    }
    foot.cut_right(8.0);
    let (says, col): (String, Color) = match (&r.found, chosen) {
        (_, Some(t)) => (t.split_whitespace().collect::<Vec<_>>().join(" "), c.text),
        (Found::Reading, _) => (tr("Reading the text…").into(), c.dim),
        (Found::Unable, _) => (format!("{}. {}", tr("Windows cannot read text here"), tr("Add a language with text recognition in the settings of Windows")), c.dim),
        _ if !there => (tr("There are no words in this picture").into(), c.dim),
        _ => (tr("Drag over the words you want, or click twice on one.").into(), c.dim),
    };
    ui.text(&says, foot, 13.5, 400, col);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::studio;

    fn reader(w: f32, h: f32) -> Reader {
        Reader::new(1, Some((w, h)))
    }
    const A: Rect = Rect { x: 20.0, y: 64.0, w: 1000.0, h: 700.0 };

    #[test]
    fn a_picture_opens_so_that_it_can_be_read() {
        // Whole, and small ones a little larger.
        assert_eq!(reader(2000.0, 1000.0).place(A), rect(20.0, 164.0, 1000.0, 500.0));
        assert_eq!(reader(200.0, 100.0).place(A), rect(370.0, 339.0, 300.0, 150.0));
        // A long one from its beginning, as wide as there is room.
        assert_eq!(reader(1000.0, 20_000.0).place(A), rect(20.0, 64.0, 1000.0, 20_000.0));
        assert_eq!(reader(400.0, 20_000.0).place(A).w, 400.0);
    }
    #[test]
    fn what_is_seen_moves_to_its_ends_and_not_beyond() {
        let mut r = reader(1000.0, 2000.0);
        assert!(r.go(A, 0.0, 300.0) && r.place(A).y == A.y - 300.0);
        assert!(r.go(A, 50.0, 5000.0) && r.place(A) == rect(20.0, A.bottom() - 2000.0, 1000.0, 2000.0));
        assert!(!r.go(A, 0.0, 10.0));
        // No way back has to be made up for.
        assert!(r.go(A, 0.0, -10.0) && r.place(A).bottom() == A.bottom() + 10.0);
        assert!(!reader(1000.0, 700.0).go(A, 5.0, 5.0));
    }
    #[test]
    fn what_is_under_the_pointer_stays_there_when_it_grows() {
        let mut r = reader(1000.0, 2000.0);
        r.go(A, 0.0, 400.0);
        let on = r.point(A, 300.0, 500.0);
        assert!(r.zoom(A, 3.0, 300.0, 500.0));
        let now = r.point(A, 300.0, 500.0);
        assert!((on.0 - now.0).abs() < 0.1 && (on.1 - now.1).abs() < 0.1, "{on:?} {now:?}");
        // As far as it goes, and back: never smaller than whole.
        assert!(r.zoom(A, 90.0, 300.0, 500.0) && !r.zoom(A, 1.0, 300.0, 500.0));
        assert!(r.zoom(A, -90.0, 300.0, 500.0) && r.place(A).h <= A.h + 0.1 && !r.zoom(A, -1.0, 300.0, 500.0));
        r.unzoom();
        assert_eq!(r.place(A), rect(20.0, 64.0, 1000.0, 2000.0));
    }
    #[test]
    fn copying_is_offered_for_what_there_is() {
        let (gfx, _queue) = studio();
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        let ctx = Ctx { apps: 0, monitor: 0, w: 1536.0, h: 864.0 };
        let offered = |st: &State| {
            let (w, h) = size(st, ctx);
            assert!(w <= ctx.w && h <= ctx.h - 80.0);
            let mut acts = vec![];
            let all = |p: &mut smooth_compose::Painter| {
                let mut ui = Ui::new(p, st, ctx);
                draw(&mut ui);
                acts = ui.out.spots.iter().filter_map(|s| if let Act::TakeWords(all) = s.act { Some(all) } else { None }).collect();
            };
            gfx.offscreen(w as u32, h as u32, 1.0, all).unwrap();
            acts
        };
        assert!(offered(&st).is_empty(), "nothing is open");
        st.reader = Some(reader(800.0, 600.0));
        assert!(offered(&st).is_empty(), "nothing is read yet");
        let word = |text: &str, x: f32| smooth_core::written::Word { text: text.into(), at: rect(x, 0.0, 30.0, 20.0) };
        let words = Written { w: 800.0, h: 600.0, lines: vec![smooth_core::written::Line { words: vec![word("The", 0.0), word("boat", 40.0)] }] };
        for (found, chosen, expect) in
            [(Found::There(Written::default()), None, vec![]), (Found::Unable, None, vec![]), (Found::There(words.clone()), None, vec![true]), (Found::There(words), Some((1, 1)), vec![false, true])]
        {
            let r = st.reader.as_mut().unwrap();
            (r.found, r.chosen) = (found, chosen);
            assert_eq!(offered(&st), expect);
        }
        let r = st.reader.unwrap();
        assert_eq!((r.text(false).as_deref(), r.text(true).as_deref()), (Some("boat"), Some("The boat")));
    }
}
