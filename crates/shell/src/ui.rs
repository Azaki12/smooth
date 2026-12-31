//! The controls. A view is a function that draws itself and says what can be clicked;
//! anything that has to move is declared here and carried out by the compositor.
use crate::state::*;
use smooth_compose::{Align, Bitmap, Painter, TextStyle};
use smooth_core::color::{Color, Palette};
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub mod g {
    //! Glyphs of Segoe Fluent Icons.
    pub const SETTINGS: char = '\u{E713}';
    pub const SEARCH: char = '\u{E721}';
    pub const REFRESH: char = '\u{E72C}';
    pub const WIFI: [char; 5] = ['\u{EB5E}', '\u{E872}', '\u{E873}', '\u{E874}', '\u{E701}'];
    pub const ETHERNET: char = '\u{E839}';
    pub const OFFLINE: char = '\u{F384}';
    pub const BLUETOOTH: char = '\u{E702}';
    pub const VOLUME: [char; 4] = ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];
    pub const MUTE: char = '\u{E74F}';
    pub const POWER: char = '\u{E7E8}';
    pub const LOCK: char = '\u{E72E}';
    pub const MOON: char = '\u{E708}';
    pub const RESTART: char = '\u{E777}';
    pub const SIGN_OUT: char = '\u{F3B1}';
    pub const PLAY: char = '\u{F5B0}';
    pub const PAUSE: char = '\u{F8AE}';
    pub const NEXT: char = '\u{F8AD}';
    pub const PREV: char = '\u{F8AC}';
    pub const BELL: char = '\u{EA8F}';
    pub const CALENDAR: char = '\u{E787}';
    pub const ADD: char = '\u{E710}';
    pub const ZOOM_IN: char = '\u{E8A3}';
    pub const ZOOM_OUT: char = '\u{E71F}';
    pub const DOWNLOAD: char = '\u{E896}';
    pub const DELETE: char = '\u{E74D}';
    pub const PIN: char = '\u{E718}';
    pub const UNPIN: char = '\u{E77A}';
    pub const CLOSE: char = '\u{E711}';
    pub const CHECK: char = '\u{E73E}';
    pub const RIGHT: char = '\u{E76C}';
    pub const LEFT: char = '\u{E76B}';
    pub const DOWN: char = '\u{E70D}';
    pub const UP: char = '\u{E70E}';
    pub const BACK: char = '\u{E72B}';
    pub const AHEAD: char = '\u{E72A}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const FILE: char = '\u{E8A5}';
    pub const GLOBE: char = '\u{E774}';
    pub const CALC: char = '\u{E8EF}';
    pub const COPY: char = '\u{E8C8}';
    pub const PASTE: char = '\u{E77F}';
    pub const CAMERA: char = '\u{E722}';
    pub const MIC: char = '\u{E720}';
    pub const SUN: char = '\u{E706}';
    pub const NIGHT: char = '\u{F08C}';
    pub const TIMER: char = '\u{E916}';
    pub const CLOCK: char = '\u{E823}';
    pub const CPU: char = '\u{E950}';
    pub const MEMORY: char = '\u{EEA0}';
    pub const DISK: char = '\u{EDA2}';
    pub const NETWORK: char = '\u{E968}';
    pub const HEADPHONES: char = '\u{E7F6}';
    pub const SPEAKER: char = '\u{E7F5}';
    pub const KEYBOARD: char = '\u{E765}';
    pub const PERSON: char = '\u{E77B}';
    pub const BRUSH: char = '\u{E771}';
    pub const APPS: char = '\u{E71D}';
    pub const INFO: char = '\u{E946}';
    pub const LINK: char = '\u{E71B}';
    pub const SHIELD: char = '\u{EA18}';
    pub const PICTURE: char = '\u{E8B9}';
    pub const TEXT: char = '\u{E8D2}';
    pub const MORE: char = '\u{E712}';
    pub const LEAF: char = '\u{EC0A}';
    pub const SPEED: char = '\u{EC4A}';
    pub const CODE: char = '\u{E943}';
    pub const PRIVATE: char = '\u{E727}';
    pub const HOME: char = '\u{E80F}';
    pub const HIDE: char = '\u{ED1A}';
    pub const NOTE: char = '\u{E70B}';
    pub const WINDOW: char = '\u{E8A7}';
    pub const SNAP: char = '\u{E90C}';
    pub const FOCUS: char = '\u{F272}';
    pub const TODO: char = '\u{E9D5}';
    pub const STASH: char = '\u{F0E3}';
    pub const BOLT: char = '\u{E945}';
    pub const SCREEN: char = '\u{E7F4}';
    pub const PLACE: char = '\u{E707}';
    pub const CAST: char = '\u{EC15}';
    pub const PICKER: char = '\u{EF3C}';
    pub const ACCESS: char = '\u{E776}';
    pub const EDIT: char = '\u{E70F}';
    pub const CALL: char = '\u{E714}';
    pub const KEY: char = '\u{E8D7}';
    pub const STOP: char = '\u{E71A}';
    pub const SAVE: char = '\u{E74E}';
    pub const FOLD: char = '\u{E73F}';
    pub const REPAIR: char = '\u{E90F}';
    pub const GRID: char = '\u{F0E2}';
    pub const MOVE: char = '\u{E7C2}';
    pub const BOLD: char = '\u{E8DD}';
    pub const ITALIC: char = '\u{E8DB}';
    pub const UNDERLINE: char = '\u{E8DC}';
    pub const STRIKE: char = '\u{EDE0}';
    pub const ERASER: char = '\u{E75C}';
    pub const UNDO: char = '\u{E7A7}';
    pub const REDO: char = '\u{E7A6}';
    pub const LIST: char = '\u{EA37}';
    pub const HISTORY: char = '\u{E81C}';
    pub const DONE: char = '\u{E930}';
    pub const MINUS: char = '\u{E738}';
    pub const TAG: char = '\u{E8EC}';
    pub const UNLOCK: char = '\u{E785}';
    pub const BATTERY: [char; 11] = ['\u{E850}', '\u{E851}', '\u{E852}', '\u{E853}', '\u{E854}', '\u{E855}', '\u{E856}', '\u{E857}', '\u{E858}', '\u{E859}', '\u{E83F}'];
    pub const CHARGING: [char; 11] = ['\u{E85A}', '\u{E85B}', '\u{E85C}', '\u{E85D}', '\u{E85E}', '\u{E85F}', '\u{E860}', '\u{E861}', '\u{E862}', '\u{E83E}', '\u{EA93}'];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Button,
    Toggle(bool),
    Radio(bool),
    Slider,
    Field,
}

#[derive(Clone)]
pub struct Spot {
    pub r: Rect,
    pub act: Act,
    /// Right click.
    pub alt: Act,
    /// For screen readers.
    pub label: String,
    /// What it shows at the moment, also for them; may change while the button is held.
    pub detail: String,
    pub role: Role,
    /// Corner radius of the hover highlight; `None`: no highlight.
    pub glow: Option<f32>,
    /// A slider's value.
    pub value: f32,
    /// Shown in a bubble while hovering.
    pub tip: Option<String>,
    /// Can be dragged along the bar.
    pub drag: Option<String>,
    /// Something of the stash that can be dragged into other programs.
    pub take: Option<u64>,
    /// The sprite that gives way when this is pressed.
    pub pic: Option<String>,
}

/// A picture that keeps its identity between redraws, so it can glide to its new place.
#[derive(Clone)]
pub struct Sprite {
    pub key: String,
    pub r: Rect,
    pub draw: Drawn,
    /// Grows when the pointer comes near.
    pub magnify: bool,
}
#[derive(Clone)]
pub enum Drawn {
    Icon(Rc<Bitmap>, f32),
    /// The first few of what is in it, and how much of it can be seen.
    Folder(Vec<Drawn>, f32),
    /// Name to take a letter from while there is no icon.
    Letter(String),
    Dot(Color),
    /// The mark of Start.
    Mark,
}
impl PartialEq for Drawn {
    fn eq(&self, o: &Self) -> bool {
        match (self, o) {
            (Drawn::Icon(a, x), Drawn::Icon(b, y)) => Rc::ptr_eq(a, b) && x == y,
            (Drawn::Folder(a, x), Drawn::Folder(b, y)) => a == b && x == y,
            (Drawn::Letter(a), Drawn::Letter(b)) => a == b,
            (Drawn::Dot(a), Drawn::Dot(b)) => a == b,
            (Drawn::Mark, Drawn::Mark) => true,
            _ => false,
        }
    }
}

/// Everything a view declares besides what it paints.
#[derive(Default, Clone)]
pub struct Out {
    pub spots: Vec<Spot>,
    /// Where the scrolled part goes and how tall it is.
    pub body: Option<(Rect, f32)>,
    pub caret: Option<Rect>,
    /// The selection frame; it glides between places.
    pub ring: Option<(Rect, f32)>,
    /// What was just opened and should be seen.
    pub opened: Option<Rect>,
    pub sprites: Vec<Sprite>,
    pub wave: Option<(Rect, Color)>,
    pub thumbs: Vec<(isize, Rect)>,
    /// Text too long for its place: it scrolls by.
    pub marquee: Option<(Rect, String, TextStyle)>,
    /// Text fields: where the text starts, how wide it is, its size.
    pub edits: Vec<(Field, Rect, f32)>,
}

impl Out {
    fn places(&mut self) -> impl Iterator<Item = &mut Rect> {
        let one = self.body.iter_mut().map(|b| &mut b.0).chain(self.caret.iter_mut()).chain(self.ring.iter_mut().map(|r| &mut r.0)).chain(self.opened.iter_mut());
        let two = self.wave.iter_mut().map(|w| &mut w.0).chain(self.marquee.iter_mut().map(|m| &mut m.0));
        let many = self.spots.iter_mut().map(|s| &mut s.r).chain(self.sprites.iter_mut().map(|s| &mut s.r));
        one.chain(two).chain(many).chain(self.thumbs.iter_mut().map(|t| &mut t.1)).chain(self.edits.iter_mut().map(|e| &mut e.1))
    }
    /// The same seen from the other side of a page that wide.
    pub fn flip(&mut self, w: f32) {
        self.places().for_each(|r| r.x = w - r.right());
    }
    fn take(&mut self, mut o: Out, x: f32, y: f32) {
        o.places().for_each(|r| *r = r.offset(x, y));
        self.spots.append(&mut o.spots);
        self.sprites.append(&mut o.sprites);
        self.thumbs.append(&mut o.thumbs);
        self.edits.append(&mut o.edits);
        self.caret = o.caret.or(self.caret);
        self.ring = o.ring.or(self.ring);
        self.opened = o.opened.or(self.opened);
        self.wave = o.wave.or(self.wave);
        self.marquee = o.marquee.or(self.marquee.take());
    }
}

/// How tall a field of many lines is when it is that wide.
pub fn lines_tall(sh: &smooth_compose::painter::Shared, st: &State, f: Field, w: f32, size: f32) -> f32 {
    let t = st.drafts.get(&f).map(|t| if st.field == Some(f) { t.display_text() } else { t.text.clone() }).unwrap_or_default();
    // An empty one has a line too, and so has what comes after the last break.
    let (family, weight) = st.letters(f);
    sh.in_family(family, || sh.in_spans(&st.spans(f, w), || sh.measure(&(t + " "), size, weight, Some(w)).1.ceil() + 2.0))
}

pub struct Ui<'a, 'p> {
    pub p: &'a mut Painter<'p>,
    pub st: &'a State,
    pub c: Palette,
    pub out: Out,
    pub ctx: Ctx,
}

/// What depends on the screen the view is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ctx {
    /// How many app buttons fit in the bar.
    pub apps: usize,
    pub monitor: isize,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Normal,
    Quiet,
    /// There is no way back.
    Bad,
}

impl<'a, 'p> Ui<'a, 'p> {
    pub fn new(p: &'a mut Painter<'p>, st: &'a State, ctx: Ctx) -> Self {
        Ui { p, st, c: st.pal, out: Out::default(), ctx }
    }
    pub fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
        TextStyle { size, weight, align, color, wrap: false }
    }
    pub fn text(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Left));
    }
    pub fn center(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Center));
    }
    pub fn right(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Right));
    }
    /// Wrapped text. Returns its height.
    pub fn para(&self, s: &str, r: Rect, size: f32, color: Color) -> f32 {
        self.lines(s, r, size, 400, color)
    }
    pub fn lines(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) -> f32 {
        let h = self.p.shared().measure(s, size, weight, Some(r.w)).1;
        self.p.text(s, rect(r.x, r.y, r.w, h.min(r.h) + 1.0), TextStyle { size, weight, align: Align::Left, color, wrap: true });
        h
    }
    pub fn card(&self, r: Rect) {
        self.p.fill(r, 16.0, self.c.card);
    }
    /// A part that is the same in every language: who draws it sees a page of the size of `r`, read from left to right.
    pub fn fixed(&mut self, r: Rect, draw: impl FnOnce(&mut Ui)) {
        let (st, c, ctx, flip) = (self.st, self.c, self.ctx, self.p.flipped());
        let mut got = Out::default();
        self.p.inner(r, |p| {
            p.flip(false);
            let mut ui = Ui { c, ..Ui::new(p, st, ctx) };
            draw(&mut ui);
            got = ui.out;
        });
        if flip {
            got.flip(r.w);
        }
        self.out.take(got, r.x, r.y);
    }
    /// Make an area clickable.
    pub fn spot(&mut self, r: Rect, label: &str, glow: f32, act: Act) -> &mut Spot {
        self.out.spots.push(Spot {
            r,
            act,
            alt: Act::None,
            label: label.into(),
            detail: String::new(),
            role: Role::Button,
            glow: Some(glow),
            value: 0.0,
            tip: None,
            drag: None,
            take: None,
            pic: None,
        });
        self.out.spots.last_mut().unwrap()
    }
    pub fn icon_button(&mut self, r: Rect, glyph: char, label: &str, act: Act) -> &mut Spot {
        self.p.icon(glyph, r, 15.0, self.c.dim);
        self.spot(r, label, r.h / 2.0, act)
    }
    pub fn button(&mut self, r: Rect, glyph: Option<char>, label: &str, kind: Kind, act: Act) -> &mut Spot {
        let (bg, fg) = match kind {
            Kind::Primary => (self.c.accent, self.c.on_accent),
            Kind::Normal => (self.c.track, self.c.text),
            Kind::Quiet => (Color::BLACK.alpha(0.0), self.c.dim),
            Kind::Bad => (self.c.bad.alpha(0.16), self.c.bad),
        };
        let q = (r.h / 2.0).min(14.0);
        self.p.fill(r, q, bg);
        match glyph {
            Some(gl) if label.is_empty() => self.p.icon(gl, r, 14.0, fg),
            Some(gl) => {
                let w = self.p.measure(label, 13.0, 600) + 22.0;
                let mut row = r.center(w.min(r.w - 12.0), r.h);
                self.p.icon(gl, row.cut_left(16.0), 14.0, fg);
                row.cut_left(6.0);
                self.text(label, row, 13.0, 600, fg);
            }
            None => self.center(label, r.inset(8.0, 0.0), 13.0, 600, fg),
        }
        self.spot(r, label, q, act)
    }
    /// The whole row is interactive. Padding positions only the switch itself.
    pub fn toggle(&mut self, r: Rect, pad: f32, radius: f32, on: bool, label: &str, act: Act) {
        self.draw_toggle(r, pad, on);
        self.spot(r, label, radius, act).role = Role::Toggle(on);
    }
    fn draw_toggle(&self, r: Rect, pad: f32, on: bool) {
        let t = rect(r.right() - pad - 42.0, r.cy() - 12.0, 42.0, 24.0);
        self.p.fill(t, 12.0, if on { self.c.accent } else { self.c.track });
        let x = if on { t.right() - 12.0 } else { t.x + 12.0 };
        self.p.circle(x, t.cy(), 8.5, if on { self.c.on_accent } else { self.c.dim });
    }
    /// A thick slider with an icon inside.
    pub fn slider(&mut self, r: Rect, value: f32, glyph: Option<char>, label: &str, slide: Slide) {
        let v = value.clamp(0.0, 1.0);
        let q = r.h / 2.0;
        self.p.fill(r, q, self.c.track);
        let fill = rect(r.x, r.y, (r.h + (r.w - r.h) * v).max(r.h), r.h);
        self.p.fill(fill, q, self.c.accent);
        if let Some(gl) = glyph {
            self.p.icon(gl, rect(r.x, r.y, r.h, r.h), (r.h * 0.44).min(17.0), self.c.on_accent);
        }
        let s = self.spot(r, label, q, Act::Slide(slide));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
    /// How wide a part of a choice has to be for its words.
    pub fn segment(&self, label: &str) -> f32 {
        self.p.measure(label, 12.5, 600).ceil() + 9.0
    }
    pub fn segments(&mut self, r: Rect, items: &[(String, bool, Act)]) {
        self.p.fill(r, 12.0, self.c.well);
        let mut cells = r.inset(3.0, 3.0).columns(items.len(), 3.0);
        // Equal parts, unless somebody needs more than theirs. Then all get what they need and share the rest.
        let need: Vec<f32> = items.iter().map(|i| self.segment(&i.0)).collect();
        if cells.iter().zip(&need).any(|(c, n)| c.w < *n) {
            let mut x = r.x + 3.0;
            let more = (cells.iter().map(|c| c.w).sum::<f32>() - need.iter().sum::<f32>()) / items.len() as f32;
            for (c, n) in cells.iter_mut().zip(&need) {
                (c.x, c.w) = (x, n + more);
                x += c.w + 3.0;
            }
        }
        for ((label, on, act), cell) in items.iter().zip(cells) {
            if *on {
                self.p.fill(cell, 9.5, self.c.raised);
            }
            self.center(label, cell.inset(4.0, 0.0), 12.5, if *on { 600 } else { 400 }, if *on { self.c.text } else { self.c.dim });
            let s = self.spot(cell, label, 9.5, act.clone());
            s.role = Role::Radio(*on);
        }
    }
    pub fn field(&mut self, r: Rect, f: Field, placeholder: &str, glyph: Option<char>, size: f32) {
        self.field_with(r, f, placeholder, glyph, size, "");
    }
    /// One that says at its end what it makes of the text so far.
    pub fn field_with(&mut self, r: Rect, f: Field, placeholder: &str, glyph: Option<char>, size: f32, means: &str) {
        let on = self.st.field == Some(f);
        self.p.fill(r, (r.h / 2.0).min(14.0), if on { self.c.raised } else { self.c.well });
        let mut a = r.inset(14.0, 0.0);
        if let Some(gl) = glyph {
            self.p.icon(gl, a.cut_left(18.0), 15.0, self.c.dim);
            a.cut_left(8.0);
        }
        let s = self.spot(r, placeholder, 14.0, Act::Field(f));
        s.role = Role::Field;
        s.glow = None;
        s.detail = means.into();
        if !means.is_empty() {
            let w = (self.p.measure(means, 12.0, 600) + 2.0).min(a.w * 0.6);
            self.right(means, a.cut_right(w), 12.0, 600, self.c.accent);
            a.cut_right(10.0);
        }
        self.edit(a, f, placeholder, size);
    }
    /// The text of a field, its selection, inline IME composition and caret.
    pub fn edit(&mut self, a: Rect, f: Field, placeholder: &str, size: f32) {
        let empty = Default::default();
        let t = self.st.drafts.get(&f).unwrap_or(&empty);
        let on = self.st.field == Some(f);
        let secret = f == Field::WifiPassword;
        let mask = |s: String| if secret { "•".repeat(s.chars().count()) } else { s };
        let shown = mask(if on { t.display_text() } else { t.text.clone() });
        if shown.is_empty() {
            self.text(placeholder, a, size, 400, self.c.faint);
        }
        let sh = self.p.shared();
        let caret = sh.caret_in(&shown, size, 400, None, if on { t.display_caret() } else { t.caret }).x.max(0.0);
        let places = |range| sh.marks_in(&shown, size, 400, None, range);
        let preedit = t.preedit_range().filter(|_| on);
        let marked = Some(t.selection()).filter(|m| on && preedit.is_none() && m.0 != m.1);
        // Keep the caret in view.
        let shift = (caret - a.w + 4.0).max(0.0);
        self.out.edits.push((f, rect(a.x - shift, a.y, a.w + shift, a.h), size));
        self.p.clip(a.inset(-1.0, 0.0));
        for m in marked.into_iter().flat_map(places) {
            self.p.fill(rect(a.x + m.x - shift, a.cy() - size * 0.75, m.w, size * 1.5), 4.0, self.c.accent.alpha(0.35));
        }
        if !shown.is_empty() {
            self.text(&shown, rect(a.x - shift, a.y, a.w + shift + 1000.0, a.h), size, 400, self.c.text);
        }
        for m in preedit.into_iter().flat_map(places) {
            let y = a.cy() + size * 0.65;
            self.p.fill(rect(a.x + m.x - shift, y, m.w, 1.5), 0.75, self.c.accent.alpha(0.85));
        }
        self.p.unclip();
        if on {
            self.out.caret = Some(rect(a.x + caret - shift, a.cy() - size * 0.7, 1.6, size * 1.4));
        }
    }
    /// The same for a field of many lines, which is as tall as they are. The whole of `a` is the place to click.
    pub fn edit_lines(&mut self, a: Rect, f: Field, placeholder: &str, size: f32) {
        let ((family, weight), sh) = (self.st.letters(f), self.p.shared());
        let spans = self.st.spans(f, a.w);
        if spans.is_empty() {
            return sh.in_family(family, || self.edit_lines_in(a, f, placeholder, size, weight));
        }
        // It lies on white paper.
        let was = std::mem::replace(&mut self.c.text, crate::sheet::INK);
        sh.in_family(family, || sh.in_spans(&spans, || self.edit_lines_in(a, f, placeholder, size, weight)));
        self.c.text = was;
    }
    fn edit_lines_in(&mut self, a: Rect, f: Field, placeholder: &str, size: f32, weight: u16) {
        let empty = Default::default();
        let t = self.st.drafts.get(&f).unwrap_or(&empty);
        let on = self.st.field == Some(f);
        let shown = if on { t.display_text() } else { t.text.clone() };
        let (sh, c) = (self.p.shared(), self.c);
        let s = self.spot(a, placeholder, 8.0, Act::Field(f));
        s.role = Role::Field;
        s.glow = None;
        self.out.edits.push((f, a, size));
        let style = TextStyle { size, weight, align: Align::Left, color: c.text, wrap: true };
        if shown.is_empty() {
            self.p.text(placeholder, a, TextStyle { color: c.faint, ..style });
        }
        let styled = Some(&self.st.sheet).filter(|s| f == Field::Snippet && s.rich.is_some());
        for (from, to, back) in styled.iter().filter(|_| !t.composing()).flat_map(|s| s.backs()) {
            for m in sh.marks_in(&shown, size, weight, Some(a.w), (from, to)) {
                self.p.fill(m.offset(a.x, a.y), 0.0, back);
            }
        }
        if let Some(s) = styled {
            s.album(self, &shown, a);
        }
        let (from, to) = t.selection();
        if on && from != to && !t.composing() {
            for m in sh.marks_in(&shown, size, weight, Some(a.w), (from, to)) {
                self.p.fill(m.offset(a.x, a.y), 3.0, c.accent.alpha(0.35));
            }
        }
        self.p.text(&shown, a, style);
        if let Some(range) = t.preedit_range().filter(|_| on) {
            for m in sh.marks_in(&shown, size, weight, Some(a.w), range) {
                self.p.fill(rect(a.x + m.x, a.y + m.bottom() - 1.5, m.w, 1.5), 0.75, c.accent.alpha(0.85));
            }
        }
        if on {
            let r = sh.caret_in(&shown, size, weight, Some(a.w), t.display_caret());
            self.out.caret = Some(rect(a.x + r.x.clamp(0.0, (a.w - 1.6).max(0.0)), a.y + r.y, 1.6, r.h));
        }
    }
    /// Draw an app or file picture, or its first letter until it arrives.
    /// The mark of a picture that is somewhere else for now.
    pub fn faint(&self, i: &IconRef, r: Rect) {
        if let IconRef::App(k) | IconRef::File(k) = i {
            if let Some(b) = self.st.icon(k) {
                self.p.image_fit(&b, r, 0.3);
            }
        }
    }
    pub fn picture(&self, i: &IconRef, r: Rect) {
        // Out of sight there is no need to load anything either.
        if !self.p.sees(r) {
            return;
        }
        match i {
            IconRef::Glyph(gl) => self.p.icon(*gl, r, r.h * 0.56, self.c.text),
            IconRef::App(k) | IconRef::File(k) => match self.st.icon(k) {
                Some(b) => self.p.image_fit(&b, r, 1.0),
                None => letter(self.p, &self.c, &self.st.app_name(k), r),
            },
        }
    }
    /// Who a notification is from: their picture with the app in the corner, or just the app.
    pub fn sender(&self, n: &smooth_platform::notify::Note, r: Rect) {
        let app = if n.aumid.is_empty() { IconRef::Glyph(g::BELL) } else { IconRef::App(self.st.sender(n)) };
        match n.face.as_ref().filter(|_| self.p.sees(r)).and_then(|f| Some((self.st.icon(&format!("{}{}", crate::icons::FACE, f.path))?, f.round))) {
            Some((b, round)) => {
                self.p.image(&b, r, if round { r.h / 2.0 } else { r.h * 0.26 }, 1.0);
                if !n.aumid.is_empty() {
                    let s = (r.h * 0.5).round();
                    self.picture(&app, rect(r.right() - s + 3.0, r.bottom() - s + 3.0, s, s));
                }
            }
            None => self.picture(&app, r),
        }
    }
    pub fn empty(&self, r: Rect, glyph: char, title: &str, sub: &str) {
        let a = r.center(r.w - 40.0, 78.0);
        self.p.icon(glyph, rect(a.x, a.y, a.w, 26.0), 22.0, self.c.faint);
        self.center(title, rect(a.x, a.y + 32.0, a.w, 20.0), 13.0, 600, self.c.dim);
        self.center(sub, rect(a.x, a.y + 52.0, a.w, 18.0), 12.0, 400, self.c.faint);
    }
}

pub fn letter(p: &Painter, c: &Palette, name: &str, r: Rect) {
    p.fill(r, r.h * 0.26, c.track);
    let l: String = name.chars().next().unwrap_or('?').to_uppercase().collect();
    p.text(&l, r, Ui::style(r.h * 0.5, 600, c.dim, Align::Center));
}

pub fn draw_sprite(p: &Painter, c: &Palette, d: &Drawn, r: Rect) {
    match d {
        Drawn::Icon(b, o) => p.image_fit(b, r, *o),
        Drawn::Letter(n) => letter(p, c, n, r),
        Drawn::Folder(all, o) => {
            p.fill(r, r.h * 0.28, c.track.alpha(c.track.a * o));
            p.stroke(r, r.h * 0.28, 1.0, c.line.alpha(c.line.a * o));
            let (edge, gap) = ((r.h * 0.13).round(), (r.h * 0.06).max(1.0));
            let s = (r.h - 2.0 * edge - gap) / 2.0;
            for (n, d) in all.iter().take(4).enumerate() {
                let q = rect(r.x + edge + (n % 2) as f32 * (s + gap), r.y + edge + (n / 2) as f32 * (s + gap), s, s);
                match d {
                    Drawn::Icon(b, _) => p.image_fit(b, q, *o),
                    d => draw_sprite(p, c, d, q),
                }
            }
        }
        Drawn::Dot(col) => p.fill(r, r.h / 2.0, *col),
        // Four drops around a point.
        Drawn::Mark => {
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let s = r.h * 0.285;
                let q = rect(r.cx() + if dx < 0.0 { -s - 1.0 } else { 1.0 }, r.cy() + if dy < 0.0 { -s - 1.0 } else { 1.0 }, s, s);
                p.fill(q, s * 0.38, if dx * dy > 0.0 { c.accent } else { c.accent.mix(c.text, 0.55) });
            }
        }
    }
}

/// `1,5 GB` style, short.
pub fn bytes(n: u64) -> String {
    let n = n as f64;
    let (v, u) = match n {
        n if n >= 1e12 => (n / 1099511627776.0, "TB"),
        n if n >= 1e9 => (n / 1073741824.0, "GB"),
        n if n >= 1e6 => (n / 1048576.0, "MB"),
        _ => (n / 1024.0, "KB"),
    };
    let s = if v >= 100.0 || u == "KB" { format!("{v:.0}") } else { format!("{v:.1}") };
    format!("{} {}", if smooth_core::i18n::decimal_comma() { s.replace('.', ",") } else { s }, smooth_core::i18n::tr(u))
}
