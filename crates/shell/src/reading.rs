//! Choosing from what is written in a picture that is open: with the pointer, the wheel and the keys.
use crate::app::{App, Tick};
use crate::input::Grab;
use crate::jobs;
use crate::overlay::Slot;
use crate::state::*;
use crate::views::topic;
use crate::views::words::{window, Found, Reader};
use crate::win;
use smooth_compose::Bitmap;
use smooth_core::written::Written;
use smooth_core::Rect;
use smooth_platform::image::Pixels;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// What the thread that reads a picture tells about it, one after the other.
pub enum Read {
    /// How it looks, and how large it is in its own points. `None`: it is gone.
    Picture(Option<(Pixels, (f32, f32))>),
    Text(Option<Written>),
}
/// Choosing words with the button held.
#[derive(Clone, Copy, Debug)]
pub struct Choosing {
    pub win: isize,
    /// The word it began at.
    from: usize,
    /// Where it was pressed, and how far the pointer has to go before that means more than a click.
    pressed: (f32, f32),
    far: f32,
    /// Where the pointer is now.
    at: (f32, f32),
}
/// How far the pointer goes between two clicks that belong together, and before a click becomes a drag.
const STILL: f32 = 4.0;
/// How far one notch of the wheel goes.
const NOTCH: f32 = 90.0;
/// How often the picture moves on while words are chosen beyond its edge.
const PACE: u64 = 30;

/// How far the picture moves on by itself, for a pointer that far beyond the edge.
fn pull(from: f32, to: f32, v: f32) -> f32 {
    let off = if v < from { v - from } else { (v - to).max(0.0) };
    (off * 0.35).clamp(-60.0, 60.0)
}

impl App {
    /// Open a picture to choose from what is written in it.
    pub fn open_words(&mut self, path: String, monitor: isize) {
        let size = self.st.stash.items.iter().find(|i| i.is_image() && i.face() == Some(&path)).and_then(|i| i.picture).map(|p| (p.w as f32, p.h as f32));
        self.open(What::Words, Some(monitor), None);
        self.reads += 1;
        self.st.reader = Some(Reader::new(self.reads, size));
        self.dirty |= topic::PICTURE;
        jobs::reader(&self.link, self.reads, path);
    }
    pub fn read(&mut self, turn: u64, what: Read) {
        let Some(r) = self.st.reader.as_mut().filter(|r| r.turn == turn) else { return };
        match what {
            Read::Picture(Some((p, size))) => (r.size, r.picture) = (Some(size), Some(Bitmap::new(p.w, p.h, p.bgra))),
            Read::Picture(None) => r.found = Found::There(Written::default()),
            Read::Text(t) => {
                r.found = t.map_or(Found::Unable, Found::There);
                // What was only a cursor may be above a word now.
                self.hover = None;
            }
        }
        self.dirty |= topic::PICTURE;
    }
    /// The part of the screen the picture is seen through.
    fn reader_window(&self, n: usize) -> Option<Rect> {
        let r = self.screens[n].surface(Slot::Sheet).filter(|s| s.what == What::Words)?.rect;
        Some(window((r.w, r.h)).offset(r.x, r.y))
    }
    /// Whether there is a word at that point of a screen.
    pub fn over_word(&self, n: usize, x: f32, y: f32) -> bool {
        let (Some(a), Some(r)) = (self.reader_window(n), &self.st.reader) else { return false };
        let (px, py) = r.point(a, x, y);
        a.contains(x, y) && r.words().is_some_and(|w| w.word_at(px, py).is_some())
    }
    fn choose_words(&mut self, c: Option<(usize, usize)>) {
        if let Some(r) = self.st.reader.as_mut().filter(|r| r.chosen != c) {
            r.chosen = c;
            self.dirty |= topic::PICTURE;
        }
    }
    /// Pressed on the picture. Once and dragged: from there on. Twice: that word. Three times: its line.
    pub fn press_words(&mut self, n: usize, x: f32, y: f32) -> Grab {
        let time = Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
        let more = self.pressed_word.is_some_and(|(t, (px, py), _)| t.elapsed() < time && (x - px).hypot(y - py) < STILL);
        let times = if more { self.pressed_word.map_or(1, |p| p.2 % 3 + 1) } else { 1 };
        self.pressed_word = Some((Instant::now(), (x, y), times));
        let (Some(a), Some(r)) = (self.reader_window(n), &self.st.reader) else { return Grab::None };
        let (px, py) = r.point(a, x, y);
        let Some(w) = r.words() else { return Grab::None };
        let (near, on) = (w.nearest(px, py).unwrap_or(0), w.word_at(px, py));
        let held = win::held(VK_SHIFT).then_some(r.chosen).flatten();
        let chosen = match (times, on) {
            (2, Some(on)) => Some((on, on)),
            (3, Some(on)) => Some(w.line_of(on)),
            _ => held.map(|h| (h.0, near)),
        };
        self.choose_words(chosen);
        // Holding still after the second click may not undo it.
        let far = if times > 1 { 3.0 * STILL } else { STILL };
        Grab::Words(Choosing { win: self.screens[n].input, from: held.map_or(near, |h| h.0), pressed: (x, y), far, at: (x, y) })
    }
    /// The pointer goes on with the button held.
    pub fn drag_words(&mut self, n: usize, mut c: Choosing, x: f32, y: f32) {
        c.at = (x, y);
        if (x - c.pressed.0).hypot(y - c.pressed.1) > c.far {
            c.far = 0.0;
        }
        self.grab = Grab::Words(c);
        if c.far > 0.0 {
            return;
        }
        let (Some(a), Some(r)) = (self.reader_window(n), &self.st.reader) else { return };
        let (px, py) = r.point(a, x.clamp(a.x, a.right()), y.clamp(a.y, a.bottom()));
        if let Some(to) = r.words().and_then(|w| w.nearest(px, py)) {
            self.choose_words(Some((c.from, to)));
        }
        if !a.contains(x, y) {
            self.after(Tick::Haul, PACE);
        }
    }
    /// The pointer is held beyond the edge of the picture: more of it comes into view.
    pub fn pull_words(&mut self) {
        let Grab::Words(c) = self.grab else { return };
        let Some(n) = self.index(c.win) else { return };
        let Some(a) = self.reader_window(n) else { return };
        let (dx, dy) = (pull(a.x, a.right(), c.at.0), pull(a.y, a.bottom(), c.at.1));
        if self.st.reader.as_mut().is_some_and(|r| r.go(a, dx, dy)) {
            self.dirty |= topic::PICTURE;
            self.drag_words(n, c, c.at.0, c.at.1);
        }
    }
    /// The wheel moves the picture, sideways with Shift, and makes it larger or smaller with Ctrl.
    pub fn wheel_words(&mut self, n: usize, notches: f32, x: f32, y: f32) {
        let Some(a) = self.reader_window(n) else { return };
        let Some(r) = &mut self.st.reader else { return };
        let moved = match (win::held(VK_CONTROL), win::held(VK_SHIFT)) {
            (true, _) => r.zoom(a, notches, x.clamp(a.x, a.right()), y.clamp(a.y, a.bottom())),
            (_, true) => r.go(a, -notches * NOTCH, 0.0),
            _ => r.go(a, 0.0, -notches * NOTCH),
        };
        if moved {
            self.dirty |= topic::PICTURE;
            if let Grab::Words(c) = self.grab {
                self.drag_words(n, c, x, y);
            }
        }
    }
    fn at_words(&mut self, f: impl FnOnce(&mut Reader, Rect) -> bool) {
        let Some(a) = (0..self.screens.len()).find_map(|n| self.reader_window(n)) else { return };
        if self.st.reader.as_mut().is_some_and(|r| f(r, a)) {
            self.dirty |= topic::PICTURE;
        }
    }
    pub fn zoom_words(&mut self, larger: bool) {
        self.at_words(|r, a| r.zoom(a, if larger { 1.0 } else { -1.0 }, a.cx(), a.cy()));
    }
    /// Copy what is chosen, or everything, and be done with it.
    pub fn take_words(&mut self, all: bool) {
        if let Some(t) = self.st.reader.as_ref().and_then(|r| r.text(all)) {
            self.close(true);
            self.words_read(Some(t), false);
        }
    }
    /// Keys that mean something while a picture is open to choose from.
    pub fn words_key(&mut self, k: VIRTUAL_KEY, ctrl: bool) -> bool {
        if self.panel() != Some(&What::Words) || self.shown.menu.is_some() {
            return false;
        }
        match k {
            VK_C | VK_INSERT if ctrl => self.take_words(false),
            VK_A if ctrl => {
                let n = self.st.reader.as_ref().and_then(|r| r.words()).map_or(0, |w| w.len());
                self.choose_words(n.checked_sub(1).map(|last| (0, last)));
            }
            VK_OEM_PLUS | VK_ADD if ctrl => self.zoom_words(true),
            VK_OEM_MINUS | VK_SUBTRACT if ctrl => self.zoom_words(false),
            VK_0 | VK_NUMPAD0 if ctrl => self.at_words(|r, _| {
                r.unzoom();
                true
            }),
            VK_UP => self.at_words(|r, a| r.go(a, 0.0, -NOTCH)),
            VK_DOWN => self.at_words(|r, a| r.go(a, 0.0, NOTCH)),
            VK_LEFT => self.at_words(|r, a| r.go(a, -NOTCH, 0.0)),
            VK_RIGHT => self.at_words(|r, a| r.go(a, NOTCH, 0.0)),
            VK_PRIOR => self.at_words(|r, a| r.go(a, 0.0, 40.0 - a.h)),
            VK_NEXT => self.at_words(|r, a| r.go(a, 0.0, a.h - 40.0)),
            VK_HOME => self.at_words(|r, a| r.go(a, 0.0, -1e6)),
            VK_END => self.at_words(|r, a| r.go(a, 0.0, 1e6)),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_picture_only_moves_on_beyond_its_edge() {
        assert_eq!((pull(0.0, 100.0, 50.0), pull(0.0, 100.0, 100.0), pull(0.0, 100.0, 0.0)), (0.0, 0.0, 0.0));
        assert!(pull(0.0, 100.0, 120.0) > 0.0 && pull(0.0, 100.0, -20.0) < 0.0);
        assert_eq!((pull(0.0, 100.0, 9000.0), pull(0.0, 100.0, -9000.0)), (60.0, -60.0));
    }
}
