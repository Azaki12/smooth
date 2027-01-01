//! A small vocabulary for drawing interface: rounded boxes, text, icons, rings, charts.
//! All coordinates are device-independent pixels.
use crate::gfx::Gfx;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_numerics::{Matrix3x2, Vector2};

const ICONS: &str = "Segoe Fluent Icons";
const ICONS_FALLBACK: &str = "Segoe MDL2 Assets";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}
impl Align {
    fn other(self) -> Align {
        match self {
            Align::Left => Align::Right,
            Align::Center => Align::Center,
            Align::Right => Align::Left,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: u16,
    pub align: Align,
    pub color: Color,
    /// Break into lines instead of ending with an ellipsis.
    pub wrap: bool,
}

type Key = (usize, u32, u16, Align, bool, bool, bool);

/// Whether a text runs from right to left. In a language that does, one that starts with a foreign name does as well.
fn backwards(s: &str, language: bool) -> bool {
    let such = |c: char| matches!(c as u32, 0x0590..=0x08ff | 0xfb1d..=0xfdff | 0xfe70..=0xfeff) && !c.is_numeric();
    let first = s.chars().find(|c| c.is_alphabetic());
    first.is_some_and(such) || language && s.chars().any(such)
}
/// Wide enough for any line.
const ENDLESS: f32 = 1e5;

/// Fonts; the same for every device.
pub struct Shared {
    dwrite: IDWriteFactory,
    formats: RefCell<HashMap<Key, IDWriteTextFormat>>,
    family: RefCell<(HSTRING, HSTRING)>,
    /// Other typefaces that were asked for, and which one it is now: 0 is `family`.
    faces: RefCell<Vec<String>>,
    face: Cell<usize>,
    /// The language of the texts. It decides which typeface stands in for signs that the chosen one does not have.
    locale: RefCell<HSTRING>,
    /// That language is written from right to left, and so are the pages laid out.
    mirrored: Cell<bool>,
    /// How the parts of the text look that is measured or drawn now, if they are not all the same.
    spans: RefCell<Rc<Vec<Span>>>,
    /// Which typeface stands for a list of them.
    named: RefCell<HashMap<String, Option<HSTRING>>>,
    round: ID2D1StrokeStyle,
    /// Figures of equal width, so clocks and percentages do not wobble.
    tabular: IDWriteTypography,
    widths: RefCell<Widths>,
    /// Texts that did not fit where they were drawn, once somebody asked for them.
    cut: RefCell<Option<std::collections::BTreeSet<String>>>,
}

/// The size of a line of text, by its typeface, text, size and weight.
type Widths = HashMap<(usize, String, u32, u16), (f32, f32)>;

/// How a part of a text looks that is not like the rest. Counted in characters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub from: usize,
    pub to: usize,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub under: bool,
    pub strike: bool,
    /// Names of typefaces with commas between them. The first one there is.
    pub family: String,
    pub colour: Option<Color>,
    /// It is a picture of that size, and no letter.
    pub picture: Option<(f32, f32)>,
    /// Nothing about the letters: it is some whole lines that begin on this side, and run from right to left or not. Such spans are in
    /// order and leave no line out, or there is none.
    pub side: Option<(Align, bool)>,
}
/// A text is laid out at once as far as its lines begin on the same side. These parts stand one below the other.
struct Part {
    l: IDWriteTextLayout,
    /// Its first character and the one after its last, without the line break that ends it.
    from: usize,
    to: usize,
    y: f32,
    h: f32,
    back: bool,
}
/// Room for a picture in a line. Whoever wants to see it draws it there.
#[implement(IDWriteInlineObject)]
struct Room(f32, f32);
impl IDWriteInlineObject_Impl for Room_Impl {
    fn Draw(&self, _: *const core::ffi::c_void, _: Ref<IDWriteTextRenderer>, _: f32, _: f32, _: BOOL, _: BOOL, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }
    fn GetMetrics(&self) -> Result<DWRITE_INLINE_OBJECT_METRICS> {
        Ok(DWRITE_INLINE_OBJECT_METRICS { width: self.0, height: self.1, baseline: self.1, supportsSideways: false.into() })
    }
    fn GetOverhangMetrics(&self) -> Result<DWRITE_OVERHANG_METRICS> {
        Ok(DWRITE_OVERHANG_METRICS::default())
    }
    fn GetBreakConditions(&self, before: *mut DWRITE_BREAK_CONDITION, after: *mut DWRITE_BREAK_CONDITION) -> Result<()> {
        unsafe {
            (*before, *after) = (DWRITE_BREAK_CONDITION_NEUTRAL, DWRITE_BREAK_CONDITION_NEUTRAL);
        }
        Ok(())
    }
}

/// The boxes of a checklist, ticked or not. By itself a ticked one would come as a coloured picture of another size. A little smaller they
/// do not push the lines of any typeface apart.
unsafe fn boxes(l: &IDWriteTextLayout, utf: &[u16], size: f32) -> Result<()> {
    for (i, _) in utf.iter().enumerate().filter(|(_, c)| matches!(c, 0x2610 | 0x2611)) {
        let one = DWRITE_TEXT_RANGE { startPosition: i as u32, length: 1 };
        l.SetFontFamilyName(w!("Segoe UI Symbol"), one)?;
        l.SetFontSize(size * 0.9, one)?;
    }
    Ok(())
}
impl Shared {
    pub(crate) fn new(factory: &ID2D1Factory1) -> Result<Self> {
        unsafe {
            let cap = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, ..Default::default() };
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let tabular = dwrite.CreateTypography()?;
            tabular.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            Ok(Self {
                dwrite,
                tabular,
                widths: Default::default(),
                cut: Default::default(),
                formats: Default::default(),
                faces: Default::default(),
                face: Default::default(),
                family: RefCell::new(("Segoe UI Variable Text".into(), "Segoe UI Variable Display".into())),
                locale: Default::default(),
                mirrored: Default::default(),
                spans: Default::default(),
                named: Default::default(),
                round: factory.cast::<ID2D1Factory>()?.CreateStrokeStyle(&cap, None)?,
            })
        }
    }
    /// Empty name: the system's own typeface.
    pub fn set_family(&self, name: &str) {
        let sys = name.is_empty() || !self.has_family(name);
        *self.family.borrow_mut() = if sys { ("Segoe UI Variable Text".into(), "Segoe UI Variable Display".into()) } else { (name.into(), name.into()) };
        self.formats.borrow_mut().clear();
        self.widths.borrow_mut().clear();
    }
    /// Texts in another typeface, as long as `f` takes. The usual one if there is none of that name.
    pub fn in_family<R>(&self, name: &str, f: impl FnOnce() -> R) -> R {
        let mut face = 0;
        if !name.is_empty() {
            let at = self.faces.borrow().iter().position(|n| n == name);
            if let Some(n) = at.or_else(|| {
                self.has_family(name).then(|| {
                    self.faces.borrow_mut().push(name.into());
                    self.faces.borrow().len() - 1
                })
            }) {
                face = n + 1;
            }
        }
        let was = self.face.replace(face);
        let out = f();
        self.face.set(was);
        out
    }
    /// The same for a text whose parts do not all look the same.
    pub fn in_spans<R>(&self, spans: &Rc<Vec<Span>>, f: impl FnOnce() -> R) -> R {
        let was = self.spans.replace(spans.clone());
        let out = f();
        self.spans.replace(was);
        out
    }
    /// The first typeface of a list that is there.
    fn first_of(&self, list: &str) -> Option<HSTRING> {
        if let Some(n) = self.named.borrow().get(list) {
            return n.clone();
        }
        let usual = |n: &str| match n {
            "sans-serif" | "system-ui" | "-apple-system" => "Arial".to_string(),
            "serif" => "Times New Roman".into(),
            "monospace" => "Consolas".into(),
            n => n.into(),
        };
        let found = list.split(',').map(|n| usual(n.trim())).find(|n| !n.is_empty() && self.has_family(n)).map(HSTRING::from);
        self.named.borrow_mut().insert(list.into(), found.clone());
        found
    }
    /// Make the parts of a text look as they should. `brush`: only for drawing.
    unsafe fn wear(&self, l: &IDWriteTextLayout, text: &str, spans: &[Span], brush: impl Fn(Color) -> Option<ID2D1SolidColorBrush>) -> Result<()> {
        if spans.is_empty() {
            return Ok(());
        }
        let at = units(text);
        for s in spans.iter() {
            let (Some(from), to, None) = (at.get(s.from).copied(), at[s.to.min(at.len() - 1)], s.side) else { continue };
            let one = DWRITE_TEXT_RANGE { startPosition: from, length: to.saturating_sub(from) };
            if one.length == 0 {
                continue;
            }
            if let Some((w, h)) = s.picture {
                let room: IDWriteInlineObject = Room(w, h).into();
                l.SetInlineObject(&room, one)?;
                continue;
            }
            if let Some(f) = self.first_of(&s.family) {
                l.SetFontFamilyName(&f, one)?;
            }
            l.SetFontSize(s.size.max(1.0), one)?;
            l.SetFontWeight(if s.bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL }, one)?;
            l.SetFontStyle(if s.italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL }, one)?;
            l.SetUnderline(s.under, one)?;
            l.SetStrikethrough(s.strike, one)?;
            if let Some(b) = s.colour.and_then(&brush) {
                l.SetDrawingEffect(&b, one)?;
            }
        }
        Ok(())
    }
    /// Where the pictures among the letters are, and which sign each of them is.
    pub fn pictures_in(&self, text: &str, size: f32, weight: u16, wrap: Option<f32>) -> Vec<(usize, Rect)> {
        let spans = self.spans.borrow().clone();
        if spans.iter().all(|s| s.picture.is_none()) {
            return vec![];
        }
        let (Ok(parts), at) = (self.parts(text, size, weight, wrap), units(text)) else { return vec![] };
        let lines: Vec<Vec<DWRITE_LINE_METRICS>> = parts.iter().map(|p| lines(&p.l)).collect();
        let place = |s: &Span| {
            let (w, h) = s.picture?;
            let n = parts.iter().rposition(|p| p.from <= s.from)?;
            let (p, mut x, mut y, mut m) = (&parts[n], 0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
            unsafe { p.l.HitTestTextPosition(at.get(s.from)? - at[p.from], false, &mut x, &mut y, &mut m).ok()? };
            let mut bottom = 0.0;
            let line = lines[n].iter().find(|l| {
                bottom += l.height;
                y < bottom - 0.5
            })?;
            Some((s.from, rect(self.turned(m.left, w, wrap), p.y + bottom - line.height + line.baseline - h, w, h)))
        };
        spans.iter().filter_map(place).collect()
    }
    /// Texts that were drawn since the last call and had to be cut. Nothing is collected before the first one.
    pub fn cut(&self) -> Vec<String> {
        self.cut.replace(Some(Default::default())).into_iter().flatten().collect()
    }
    /// A tag such as `ja-JP`.
    pub fn set_locale(&self, tag: &str) {
        if *self.locale.borrow() != tag {
            *self.locale.borrow_mut() = tag.into();
            self.mirrored.set(tag.starts_with("ar"));
            self.formats.borrow_mut().clear();
            self.widths.borrow_mut().clear();
        }
    }
    /// Whether the text runs from right to left.
    pub fn backwards(&self, text: &str) -> bool {
        backwards(text, self.mirrored.get())
    }
    /// Whether it runs against the page it is on.
    pub fn against(&self, text: &str) -> bool {
        self.backwards(text) != self.mirrored.get()
    }
    /// The same for the line with the character `at`, which may run another way than the rest.
    pub fn backwards_at(&self, text: &str, at: usize) -> bool {
        let spans = self.spans.borrow();
        let side = spans.iter().filter(|s| s.side.is_some() && s.from <= at).last().and_then(|s| s.side);
        side.map_or_else(|| self.backwards(text), |s| s.1)
    }
    pub fn against_at(&self, text: &str, at: usize) -> bool {
        self.backwards_at(text, at) != self.mirrored.get()
    }
    pub fn has_family(&self, name: &str) -> bool {
        unsafe {
            let mut c = None;
            let (mut i, mut ok) = (0, BOOL(0));
            self.dwrite.GetSystemFontCollection(&mut c, false).is_ok() && c.is_some_and(|c: IDWriteFontCollection| c.FindFamilyName(&HSTRING::from(name), &mut i, &mut ok).is_ok()) && ok.as_bool()
        }
    }
    fn format(&self, size: f32, weight: u16, align: Align, wrap: bool, icon: bool, back: bool) -> Result<IDWriteTextFormat> {
        let key = (self.face.get(), (size * 100.0) as u32, weight, align, wrap, icon, back);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Ok(f.clone());
        }
        unsafe {
            let fam = self.family.borrow();
            let name = if icon {
                HSTRING::from(if self.has_family(ICONS) { ICONS } else { ICONS_FALLBACK })
            } else if let Some(name) = self.face.get().checked_sub(1).and_then(|n| self.faces.borrow().get(n).cloned()) {
                HSTRING::from(name)
            } else if size >= 18.0 {
                fam.1.clone()
            } else {
                fam.0.clone()
            };
            let f = self.dwrite.CreateTextFormat(&name, None, DWRITE_FONT_WEIGHT(weight as i32), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, &*self.locale.borrow())?;
            if back {
                f.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
            }
            // It counts from where the reading begins.
            f.SetTextAlignment(match if back { align.other() } else { align } {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            f.SetParagraphAlignment(if wrap { DWRITE_PARAGRAPH_ALIGNMENT_NEAR } else { DWRITE_PARAGRAPH_ALIGNMENT_CENTER })?;
            f.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
            if !icon {
                let dots = self.dwrite.CreateEllipsisTrimmingSign(&f)?;
                f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
            }
            self.formats.borrow_mut().insert(key, f.clone());
            Ok(f)
        }
    }
    fn layout(&self, text: &str, size: f32, weight: u16, wrap: Option<f32>, (side, back): (Align, bool), spans: &[Span]) -> Result<IDWriteTextLayout> {
        unsafe {
            let f = self.format(size, weight, side, wrap.is_some(), false, back)?;
            let utf: Vec<u16> = text.encode_utf16().collect();
            let l = self.dwrite.CreateTextLayout(&utf, &f, wrap.unwrap_or(ENDLESS), ENDLESS)?;
            boxes(&l, &utf, size)?;
            l.SetTypography(&self.tabular, DWRITE_TEXT_RANGE { startPosition: 0, length: u32::MAX })?;
            self.wear(&l, text, spans, |_| None)?;
            Ok(l)
        }
    }
    fn parts(&self, text: &str, size: f32, weight: u16, wrap: Option<f32>) -> Result<Vec<Part>> {
        let usual = (if self.mirrored.get() { Align::Right } else { Align::Left }, self.backwards(text));
        self.parts_of(text, size, usual, |t, size, side, spans| self.layout(t, size, weight, wrap, side, spans))
    }
    /// `usual`: on which side everything begins if nothing else is said of it.
    fn parts_of(&self, text: &str, size: f32, usual: (Align, bool), mut lay: impl FnMut(&str, f32, (Align, bool), &[Span]) -> Result<IDWriteTextLayout>) -> Result<Vec<Part>> {
        let spans = self.spans.borrow().clone();
        let sides: Vec<&Span> = spans.iter().filter(|s| s.side.is_some()).collect();
        if sides.is_empty() {
            return Ok(vec![Part { l: lay(text, size, usual, &spans)?, from: 0, to: usize::MAX, y: 0.0, h: f32::MAX, back: usual.1 }]);
        }
        // What is for the letters, by the part they are in.
        let mut own: Vec<Vec<Span>> = vec![vec![]; sides.len()];
        for s in spans.iter().filter(|s| s.side.is_none()) {
            let first = sides.partition_point(|p| p.from <= s.from).saturating_sub(1);
            for (n, p) in sides.iter().enumerate().skip(first).take_while(|p| p.1.from < s.to) {
                own[n].push(Span { from: s.from.max(p.from) - p.from, to: s.to - p.from, ..s.clone() });
            }
        }
        let bytes: Vec<usize> = text.char_indices().map(|c| c.0).chain([text.len()]).collect();
        let (mut out, mut y) = (Vec::with_capacity(sides.len()), 0.0);
        for (n, p) in sides.iter().enumerate() {
            let last = n + 1 == sides.len();
            let end = bytes.len() - 1;
            let (from, to) = (p.from.min(end), if last { end } else { sides[n + 1].from.saturating_sub(1).min(end) });
            let piece = &text[bytes[from]..bytes[to.max(from)]];
            // A line with nothing in it is as high as what would be written there.
            let size = own[n].first().filter(|_| piece.is_empty()).map_or(size, |s| s.size.max(1.0));
            let l = lay(piece, size, p.side.unwrap_or(usual), &own[n])?;
            let mut m = DWRITE_TEXT_METRICS::default();
            unsafe { l.GetMetrics(&mut m)? };
            out.push(Part { l, from, to: to.max(from), y, h: m.height, back: p.side.is_some_and(|s| s.1) });
            y += m.height;
        }
        Ok(out)
    }
    /// Width and height of one line, or of a wrapped paragraph.
    pub fn measure(&self, text: &str, size: f32, weight: u16, wrap: Option<f32>) -> (f32, f32) {
        let key = (self.face.get(), text.to_string(), (size * 100.0) as u32, weight);
        let same = wrap.is_none() && self.spans.borrow().is_empty();
        if let Some(m) = self.widths.borrow().get(&key).filter(|_| same) {
            return *m;
        }
        let mut m = DWRITE_TEXT_METRICS::default();
        let Ok(parts) = self.parts(text, size, weight, wrap) else { return (0.0, 0.0) };
        let mut out = (0f32, 0.0);
        for p in &parts {
            if unsafe { p.l.GetMetrics(&mut m) }.is_err() {
                return (0.0, 0.0);
            }
            out = (out.0.max(m.widthIncludingTrailingWhitespace), out.1 + m.height);
        }
        if same {
            let mut w = self.widths.borrow_mut();
            if w.len() > 2000 {
                w.clear();
            }
            w.insert(key, out);
        }
        out
    }
    /// Counted from the side where the page begins, and the other way round.
    fn turned(&self, x: f32, w: f32, wrap: Option<f32>) -> f32 {
        if self.mirrored.get() {
            wrap.unwrap_or(ENDLESS) - x - w
        } else {
            x
        }
    }
    /// Which character is at `x`, counted from the side where the page begins.
    pub fn char_at(&self, text: &str, size: f32, weight: u16, x: f32) -> usize {
        self.char_in(text, size, weight, None, (x, 1.0))
    }
    /// The same in a text broken into lines of the width `wrap`.
    pub fn char_in(&self, text: &str, size: f32, weight: u16, wrap: Option<f32>, (x, y): (f32, f32)) -> usize {
        let (mut trail, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        let Ok(parts) = self.parts(text, size, weight, wrap) else { return 0 };
        let Some(p) = parts.iter().rev().find(|p| p.y <= y).or(parts.first()) else { return 0 };
        // Not quite at its end, where the next one would be meant.
        let y = (y - p.y).min((p.h - 0.5).max(0.0));
        if unsafe { p.l.HitTestPoint(self.turned(x, 0.0, wrap), y, &mut trail, &mut inside, &mut m) }.is_err() {
            return 0;
        }
        let at = units(text);
        let to = at[p.from] + m.textPosition + if trail.as_bool() { m.length } else { 0 };
        at.partition_point(|n| *n <= to).saturating_sub(1).min(p.to)
    }
    /// Where the caret stands before character `at` of a text broken into lines: a place without a width.
    pub fn caret_in(&self, text: &str, size: f32, weight: u16, wrap: Option<f32>, at: usize) -> Rect {
        let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        let (Ok(parts), all) = (self.parts(text, size, weight, wrap), units(text)) else { return Rect::default() };
        let at = at.min(all.len() - 1);
        let Some(p) = parts.iter().rev().find(|p| p.from <= at) else { return Rect::default() };
        let _ = unsafe { p.l.HitTestTextPosition(all[at] - all[p.from], false, &mut x, &mut y, &mut m) };
        rect(self.turned(x, 0.0, wrap), p.y + y, 0.0, m.height)
    }
    /// The places of the characters from `a` to `b`, one for each line they are in.
    pub fn marks_in(&self, text: &str, size: f32, weight: u16, wrap: Option<f32>, range: (usize, usize)) -> Vec<Rect> {
        self.marks_of(text, size, weight, wrap, &[range]).into_iter().map(|m| m.1).collect()
    }
    /// The same for many of them, each place with the number of the range it is for.
    pub fn marks_of(&self, text: &str, size: f32, weight: u16, wrap: Option<f32>, ranges: &[(usize, usize)]) -> Vec<(usize, Rect)> {
        if ranges.is_empty() {
            return vec![];
        }
        let (Ok(parts), at) = (self.parts(text, size, weight, wrap), units(text)) else { return vec![] };
        let (end, mut out) = (at.len() - 1, vec![]);
        for (which, (a, b)) in ranges.iter().enumerate() {
            let (a, b) = ((*a).min(end), (*b).min(end));
            let first = parts.iter().rposition(|p| p.from <= a).unwrap_or(0);
            for p in parts[first..].iter().take_while(|p| p.from < b || p.from <= a) {
                let (from, to) = (a.max(p.from), b.min(p.to));
                if from > to {
                    // Only the line break behind it.
                    continue;
                }
                let (start, len, mut n) = (at[from] - at[p.from], at[to] - at[from], 0);
                // It says first how many there are.
                let mut all = vec![];
                unsafe {
                    let _ = p.l.HitTestTextRange(start, len, 0.0, 0.0, None, &mut n);
                    all.resize(n as usize, DWRITE_HIT_TEST_METRICS::default());
                    if p.l.HitTestTextRange(start, len, 0.0, 0.0, Some(&mut all), &mut n).is_err() {
                        continue;
                    }
                }
                // An empty line that is chosen shows a little of it too.
                out.extend(all.iter().map(|m| (m, m.width.max(4.0))).map(|(m, w)| (which, rect(self.turned(m.left, w, wrap), p.y + m.top, w, m.height))));
            }
        }
        out
    }
}
/// Where each character of a text begins, counted as Windows does, and where the last one ends.
fn units(text: &str) -> Vec<u32> {
    let mut n = 0;
    let begin = |c: char| {
        n += c.len_utf16() as u32;
        n - c.len_utf16() as u32
    };
    let mut all: Vec<u32> = text.chars().map(begin).collect();
    all.push(n);
    all
}
fn lines(l: &IDWriteTextLayout) -> Vec<DWRITE_LINE_METRICS> {
    let mut n = 0;
    unsafe {
        let _ = l.GetLineMetrics(None, &mut n);
        let mut all = vec![DWRITE_LINE_METRICS::default(); n as usize];
        match l.GetLineMetrics(Some(&mut all), &mut n) {
            Ok(()) => all,
            Err(_) => vec![],
        }
    }
}

/// An image in main memory; uploaded once per device.
pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    /// Premultiplied BGRA.
    pub bgra: Vec<u8>,
    gpu: RefCell<Option<(u64, ID2D1Bitmap1)>>,
}

impl Bitmap {
    pub fn new(w: u32, h: u32, bgra: Vec<u8>) -> Rc<Bitmap> {
        assert_eq!(bgra.len(), (w * h * 4) as usize);
        Rc::new(Bitmap { w, h, bgra, gpu: RefCell::new(None) })
    }
}

pub struct Painter<'a> {
    dc: &'a ID2D1DeviceContext,
    gfx: &'a Gfx,
    base: Matrix3x2,
    pub scale: f32,
    pub size: (f32, f32),
    /// What can be seen of the area; anything outside is not worth drawing.
    seen: Rect,
    clips: Vec<Rect>,
    /// Everything is drawn at the other side, as pages are read from there. Pictures and letters stay as they are.
    flip: Cell<bool>,
}

/// Of arrows that point where one goes on, or back, the other one.
fn turned_glyph(g: char) -> char {
    const PAIRS: [(char, char); 3] = [('\u{E76C}', '\u{E76B}'), ('\u{E72B}', '\u{E72A}'), ('\u{E7A7}', '\u{E7A6}')];
    PAIRS.iter().find_map(|(a, b)| (g == *a).then_some(*b).or((g == *b).then_some(*a))).unwrap_or(g)
}
fn c(v: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: v.r, g: v.g, b: v.b, a: v.a }
}
fn r(v: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: v.x, top: v.y, right: v.right(), bottom: v.bottom() }
}
fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

impl<'a> Painter<'a> {
    pub(crate) fn new(dc: &'a ID2D1DeviceContext, gfx: &'a Gfx, base: Matrix3x2, scale: f32, size: (f32, f32)) -> Self {
        unsafe {
            dc.SetTransform(&base);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        Self { dc, gfx, base, scale, size, seen: rect(0.0, 0.0, size.0, size.1), clips: vec![], flip: Cell::new(false) }
    }
    pub fn shared(&self) -> &'a Shared {
        &self.gfx.shared
    }
    pub fn flip(&self, on: bool) {
        self.flip.set(on);
    }
    pub fn flipped(&self) -> bool {
        self.flip.get()
    }
    /// Where that really is.
    fn real(&self, a: Rect) -> Rect {
        if self.flip.get() {
            rect(self.size.0 - a.right(), a.y, a.w, a.h)
        } else {
            a
        }
    }
    fn real_x(&self, x: f32) -> f32 {
        if self.flip.get() {
            self.size.0 - x
        } else {
            x
        }
    }
    pub fn area(&self) -> Rect {
        rect(0.0, 0.0, self.size.0, self.size.1)
    }
    /// Whether any of `a` shows.
    pub fn sees(&self, a: Rect) -> bool {
        a.x < self.seen.right() && a.right() > self.seen.x && a.y < self.seen.bottom() && a.bottom() > self.seen.y
    }
    fn brush(&self, col: Color) -> Option<ID2D1SolidColorBrush> {
        unsafe { self.dc.CreateSolidColorBrush(&c(col), None).ok() }
    }
    fn gradient(&self, stops: &[(f32, Color)], a: (f32, f32), b: (f32, f32)) -> Option<ID2D1LinearGradientBrush> {
        unsafe {
            let s: Vec<_> = stops.iter().map(|s| D2D1_GRADIENT_STOP { position: s.0, color: c(s.1) }).collect();
            let col = self.dc.cast::<ID2D1RenderTarget>().ok()?.CreateGradientStopCollection(&s, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
            self.dc.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v2(a.0, a.1), endPoint: v2(b.0, b.1) }, None, &col).ok()
        }
    }
    pub fn fill(&self, a: Rect, radius: f32, col: Color) {
        if col.a <= 0.0 || a.w <= 0.0 || a.h <= 0.0 || !self.sees(a) {
            return;
        }
        let q = radius.min(a.w / 2.0).min(a.h / 2.0);
        let a = self.real(a);
        if let Some(b) = self.brush(col) {
            unsafe { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r(a), radiusX: q, radiusY: q }, &b) }
        }
    }
    pub fn fill_gradient(&self, a: Rect, radius: f32, stops: &[(f32, Color)], horizontal: bool) {
        let q = radius.min(a.w / 2.0).min(a.h / 2.0);
        let end = if horizontal { (self.real_x(a.right()), a.y) } else { (self.real_x(a.x), a.bottom()) };
        let start = (self.real_x(a.x), a.y);
        let a = self.real(a);
        if let Some(b) = self.gradient(stops, start, end) {
            unsafe { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r(a), radiusX: q, radiusY: q }, &b) }
        }
    }
    pub fn stroke(&self, a: Rect, radius: f32, width: f32, col: Color) {
        let a = self.real(a.inset(width / 2.0, width / 2.0));
        let q = (radius - width / 2.0).max(0.0).min(a.w / 2.0).min(a.h / 2.0);
        if let Some(b) = self.brush(col) {
            unsafe { self.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r(a), radiusX: q, radiusY: q }, &b, width, None) }
        }
    }
    pub fn circle(&self, x: f32, y: f32, radius: f32, col: Color) {
        let x = self.real_x(x);
        if let Some(b) = self.brush(col) {
            unsafe { self.dc.FillEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: radius, radiusY: radius }, &b) }
        }
    }
    /// A straight line with round ends.
    pub fn line(&self, from: (f32, f32), to: (f32, f32), width: f32, col: Color) {
        if let Some(b) = self.brush(col) {
            unsafe { self.dc.DrawLine(v2(self.real_x(from.0), from.1), v2(self.real_x(to.0), to.1), &b, width, &self.gfx.shared.round) }
        }
    }
    fn path(&self, build: impl FnOnce(&ID2D1GeometrySink)) -> Option<ID2D1PathGeometry1> {
        unsafe {
            let g = self.gfx.factory.CreatePathGeometry().ok()?;
            let s = g.Open().ok()?;
            build(&s);
            s.Close().ok()?;
            Some(g)
        }
    }
    /// An arc from twelve o'clock, clockwise; `from` and `to` in 0..=1.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(&self, x: f32, y: f32, radius: f32, width: f32, from: f32, to: f32, col: Color) {
        // Clocks go the same way round everywhere.
        let x = self.real_x(x);
        let len = (to - from).clamp(0.0, 1.0);
        if len <= 0.002 {
            return;
        }
        if len >= 0.999 {
            if let Some(b) = self.brush(col) {
                unsafe { self.dc.DrawEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: radius, radiusY: radius }, &b, width, None) }
            }
            return;
        }
        let at = |t: f32| {
            let (s, c) = (t * std::f32::consts::TAU).sin_cos();
            v2(x + radius * s, y - radius * c)
        };
        let g = self.path(|s| unsafe {
            s.BeginFigure(at(from), D2D1_FIGURE_BEGIN_HOLLOW);
            s.AddArc(&D2D1_ARC_SEGMENT {
                point: at(from + len),
                size: D2D_SIZE_F { width: radius, height: radius },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if len > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        });
        if let (Some(g), Some(b)) = (g, self.brush(col)) {
            unsafe { self.dc.DrawGeometry(&g, &b, width, &self.gfx.shared.round) }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn ring(&self, x: f32, y: f32, radius: f32, width: f32, value: f32, col: Color, track: Color) {
        self.arc(x, y, radius, width, 0.0, 1.0, track);
        self.arc(x, y, radius, width, 0.0, value.clamp(0.0, 1.0), col);
    }
    /// A smooth line through `values` (0..=1, left to right), optionally with a soft fill below.
    pub fn chart(&self, a: Rect, values: &[f32], width: f32, col: Color, fill: bool) {
        if values.len() < 2 {
            return;
        }
        let step = a.w / (values.len() - 1) as f32;
        // Time runs the way one reads.
        let p = |i: usize| (self.real_x(a.x + i as f32 * step), a.bottom() - values[i].clamp(0.0, 1.0) * a.h);
        let curve = |s: &ID2D1GeometrySink| unsafe {
            for i in 1..values.len() {
                let (p0, p1) = (p(i - 1), p(i));
                let mx = (p0.0 + p1.0) / 2.0;
                s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v2(mx, p0.1), point2: v2(mx, p1.1), point3: v2(p1.0, p1.1) });
            }
        };
        if fill {
            let g = self.path(|s| unsafe {
                s.BeginFigure(v2(p(0).0, a.bottom()), D2D1_FIGURE_BEGIN_FILLED);
                s.AddLine(v2(p(0).0, p(0).1));
                curve(s);
                s.AddLine(v2(p(values.len() - 1).0, a.bottom()));
                s.EndFigure(D2D1_FIGURE_END_CLOSED);
            });
            if let (Some(g), Some(b)) = (g, self.gradient(&[(0.0, col.alpha(col.a * 0.35)), (1.0, col.alpha(0.0))], (a.x, a.y), (a.x, a.bottom()))) {
                unsafe { self.dc.FillGeometry(&g, &b, None) }
            }
        }
        let g = self.path(|s| unsafe {
            s.BeginFigure(v2(p(0).0, p(0).1), D2D1_FIGURE_BEGIN_HOLLOW);
            curve(s);
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        });
        if let (Some(g), Some(b)) = (g, self.brush(col)) {
            unsafe { self.dc.DrawGeometry(&g, &b, width, &self.gfx.shared.round) }
        }
    }
    /// One line, vertically centred in `a`, ending with an ellipsis when it does not fit.
    pub fn text(&self, s: &str, a: Rect, t: TextStyle) {
        if let Some(cut) = self.gfx.shared.cut.borrow_mut().as_mut() {
            let (w, h) = self.gfx.shared.measure(s, t.size, t.weight, t.wrap.then_some(a.w));
            if a.w > 0.0 && if t.wrap { h > a.h + 0.5 } else { w > a.w + 0.5 } {
                cut.insert(s.to_string());
            }
        }
        if s.is_empty() || a.w <= 0.0 || !self.sees(a) {
            return;
        }
        let Some(b) = self.brush(t.color) else { return };
        unsafe {
            let sh = &self.gfx.shared;
            let a = self.real(a);
            let side = if self.flip.get() { t.align.other() } else { t.align };
            // What was measured in a very wide line may be a hair short, and then the end of it would be left out.
            const HAIR: f32 = 0.1;
            let lay = |s: &str, size: f32, (side, back): (Align, bool), spans: &[Span]| {
                let f = sh.format(size, t.weight, side, t.wrap, false, back)?;
                let utf: Vec<u16> = s.encode_utf16().collect();
                let l = sh.dwrite.CreateTextLayout(&utf, &f, a.w + HAIR, a.h)?;
                let _ = l.SetTypography(&sh.tabular, DWRITE_TEXT_RANGE { startPosition: 0, length: utf.len() as u32 });
                let _ = boxes(&l, &utf, size);
                let _ = sh.wear(&l, s, spans, |c| self.brush(c));
                Ok(l)
            };
            let Ok(parts) = sh.parts_of(s, t.size, (side, sh.backwards(s)), lay) else { return };
            for p in parts.iter().filter(|p| p.y < a.h && (p.y == 0.0 || self.sees(rect(a.x, a.y + p.y, a.w, p.h)))) {
                let _ = p.l.SetMaxHeight((a.h - p.y).max(1.0));
                let hair = if p.l.GetTextAlignment() == if p.back { DWRITE_TEXT_ALIGNMENT_TRAILING } else { DWRITE_TEXT_ALIGNMENT_LEADING } { 0.0 } else { HAIR / 2.0 };
                self.dc.DrawTextLayout(v2(a.x - hair, a.y + p.y), &p.l, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP);
            }
        }
    }
    pub fn measure(&self, s: &str, size: f32, weight: u16) -> f32 {
        self.gfx.shared.measure(s, size, weight, None).0
    }
    /// How high the text gets when it is broken into lines of this width.
    pub fn height(&self, s: &str, size: f32, weight: u16, w: f32) -> f32 {
        self.gfx.shared.measure(s, size, weight, Some(w)).1
    }
    /// A glyph from the system icon font, centred in `a`.
    pub fn icon(&self, glyph: char, a: Rect, size: f32, col: Color) {
        if !self.sees(a) {
            return;
        }
        let Some(b) = self.brush(col) else { return };
        unsafe {
            let Ok(f) = self.gfx.shared.format(size, 400, Align::Center, false, true, false) else { return };
            let a = self.real(a);
            let glyph = if self.flip.get() { turned_glyph(glyph) } else { glyph };
            let mut buf = [0u16; 2];
            let grow = a.inset(-size, -size);
            self.dc.DrawText(glyph.encode_utf16(&mut buf), &f, &r(grow), &b, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        }
    }
    fn upload(&self, b: &Bitmap) -> Option<ID2D1Bitmap1> {
        let gen = self.gfx.generation();
        if let Some((g, x)) = b.gpu.borrow().as_ref() {
            if *g == gen {
                return Some(x.clone());
            }
        }
        let made = unsafe {
            self.dc.CreateBitmap(
                D2D_SIZE_U { width: b.w, height: b.h },
                Some(b.bgra.as_ptr() as _),
                b.w * 4,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                },
            )
        }
        .ok()?;
        *b.gpu.borrow_mut() = Some((gen, made.clone()));
        Some(made)
    }
    /// The image covering `a` (cropped, never stretched), with rounded corners.
    pub fn image(&self, b: &Bitmap, a: Rect, radius: f32, opacity: f32) {
        if !self.sees(a) {
            return;
        }
        let Some(img) = self.upload(b) else { return };
        let a = self.real(a);
        let k = (a.w / b.w as f32).max(a.h / b.h as f32);
        let (w, h) = (b.w as f32 * k, b.h as f32 * k);
        let m = Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: a.cx() - w / 2.0, M32: a.cy() - h / 2.0 };
        unsafe {
            let props = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
            let bp = D2D1_BRUSH_PROPERTIES { opacity, transform: m };
            if let Ok(br) = self.dc.CreateBitmapBrush(&img, Some(&props), Some(&bp)) {
                self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r(a), radiusX: radius, radiusY: radius }, &br);
            }
        }
    }
    /// The image filling `to`, seen only through `window`, whose corners are rounded.
    pub fn image_in(&self, b: &Bitmap, to: Rect, window: Rect, radius: f32) {
        let (x, y) = (to.x.max(window.x), to.y.max(window.y));
        let a = rect(x, y, to.right().min(window.right()) - x, to.bottom().min(window.bottom()) - y);
        if a.w <= 0.0 || a.h <= 0.0 || !self.sees(a) {
            return;
        }
        let Some(img) = self.upload(b) else { return };
        let (a, to) = (self.real(a), self.real(to));
        let m = Matrix3x2 { M11: to.w / b.w as f32, M12: 0.0, M21: 0.0, M22: to.h / b.h as f32, M31: to.x, M32: to.y };
        unsafe {
            let props = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
            if let Ok(br) = self.dc.CreateBitmapBrush(&img, Some(&props), Some(&D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: m })) {
                let q = radius.min(a.w / 2.0).min(a.h / 2.0);
                self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r(a), radiusX: q, radiusY: q }, &br);
            }
        }
    }
    /// The whole image inside `a`, keeping its shape.
    pub fn image_fit(&self, b: &Bitmap, a: Rect, opacity: f32) {
        if !self.sees(a) {
            return;
        }
        let Some(img) = self.upload(b) else { return };
        let k = (a.w / b.w as f32).min(a.h / b.h as f32);
        let to = r(self.real(a).center(b.w as f32 * k, b.h as f32 * k));
        unsafe { self.dc.DrawBitmap(&img, Some(&to), opacity, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None) }
    }
    /// Draw something in small inside `r`: whoever does it sees an area larger by 1/`k`.
    pub fn shrunk(&mut self, r: Rect, k: f32, draw: impl FnOnce(&mut Painter)) {
        let (b, at) = (self.base, self.real(r));
        let base = Matrix3x2 { M11: b.M11 * k, M12: b.M12 * k, M21: b.M21 * k, M22: b.M22 * k, M31: b.M31 + at.x * self.scale, M32: b.M32 + at.y * self.scale };
        let mut p = Painter::new(self.dc, self.gfx, base, self.scale * k, (r.w / k, r.h / k));
        let s = self.seen;
        p.flip(self.flipped());
        p.seen = rect((s.x - r.x) / k, (s.y - r.y) / k, s.w / k, s.h / k);
        draw(&mut p);
        drop(p);
        unsafe { self.dc.SetTransform(&self.base) }
    }
    /// Draw inside `r` as if it were a painter of its own.
    pub fn inner(&mut self, r: Rect, draw: impl FnOnce(&mut Painter)) {
        let at = self.real(r);
        let base = Matrix3x2 { M31: self.base.M31 + at.x * self.scale, M32: self.base.M32 + r.y * self.scale, ..self.base };
        let mut p = Painter::new(self.dc, self.gfx, base, self.scale, (r.w, r.h));
        p.flip(self.flipped());
        // Things may stick out of `r`, so only the outer limits count.
        p.seen = self.seen.offset(-r.x, -r.y);
        draw(&mut p);
        drop(p);
        unsafe { self.dc.SetTransform(&self.base) }
    }
    pub fn clip(&mut self, a: Rect) {
        unsafe { self.dc.PushAxisAlignedClip(&r(self.real(a)), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
        self.clips.push(self.seen);
        let s = self.seen;
        let (x, y) = (s.x.max(a.x), s.y.max(a.y));
        self.seen = rect(x, y, (s.right().min(a.right()) - x).max(0.0), (s.bottom().min(a.bottom()) - y).max(0.0));
    }
    pub fn unclip(&mut self) {
        if let Some(s) = self.clips.pop() {
            self.seen = s;
            unsafe { self.dc.PopAxisAlignedClip() }
        }
    }
    /// Black pixels of a rounded, blurred box: the shadow texture.
    pub(crate) fn raw(&self, w: u32, h: u32, bgra: &[u8]) {
        let b = Bitmap { w, h, bgra: bgra.to_vec(), gpu: RefCell::new(None) };
        if let Some(img) = self.upload(&b) {
            unsafe { self.dc.DrawBitmap(&img, Some(&r(rect(0.0, 0.0, w as f32 / self.scale, h as f32 / self.scale))), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None) }
        }
    }
}

impl Drop for Painter<'_> {
    fn drop(&mut self) {
        while !self.clips.is_empty() {
            self.unclip();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_text_runs_the_way_it_is_written() {
        for (s, language, back) in [
            ("Hello", true, false),
            ("مرحبا", false, true),
            ("مرحبا", true, true),
            ("Smooth يعمل", true, true),
            ("Smooth يعمل", false, false),
            ("12:30", true, false),
            ("3 نوافذ", true, true),
            ("", true, false),
        ] {
            assert_eq!(backwards(s, language), back, "{s}");
        }
    }
    #[test]
    fn a_caret_is_where_one_would_click_for_it() {
        let sh = crate::Gfx::fonts().unwrap();
        for tag in ["en", "ar"] {
            sh.set_locale(tag);
            for (text, wrap) in [("Hello there", None), ("مرحبا بكم", None), ("one two three four five six", Some(80.0)), ("واحد اثنان ثلاثة أربعة خمسة", Some(80.0))] {
                let wide = sh.measure(text, 14.0, 400, wrap).0;
                for at in 0..=text.chars().count() {
                    let c = sh.caret_in(text, 14.0, 400, wrap, at);
                    assert!(c.x > -1.0 && c.x < wrap.unwrap_or(wide) + 1.0, "{tag} {text} {at}: {c:?}");
                    let hit = sh.char_in(text, 14.0, 400, wrap, (c.x, c.cy()));
                    // Before the first letter of a line is also behind the last one of the line above.
                    assert!(hit.abs_diff(at) <= 1, "{tag} {text}: {at}, {hit}");
                }
                assert!(sh.caret_in(text, 14.0, 400, wrap, 0).x < 1.0 || sh.against(text), "{tag} {text}: it begins where the page does");
                let marks = sh.marks_in(text, 14.0, 400, wrap, (0, text.chars().count()));
                // A space at the end of a line sticks out of it.
                assert!(marks.iter().all(|m| m.x > -5.0 && m.right() < wrap.unwrap_or(wide) + 5.0), "{tag} {text}: {marks:?}");
            }
        }
    }
    /// Lines that run another way stand below each other like all others, and each begins on its side.
    #[test]
    fn every_line_begins_on_its_own_side() {
        let sh = crate::Gfx::fonts().unwrap();
        let text = "one\n12\nשלום\n\n\u{fffc} middle";
        let side = |from, to, a, back| Span { from, to, side: Some((a, back)), ..Default::default() };
        let pic = Span { from: 13, to: 14, picture: Some((20.0, 10.0)), ..Default::default() };
        for tag in ["en", "ar"] {
            sh.set_locale(tag);
            let x = |x: f32, w: f32| if tag == "ar" { 200.0 - x - w } else { x };
            sh.in_spans(&Rc::new(vec![pic.clone(), side(0, 7, Align::Left, false), side(7, 13, Align::Right, true), side(13, 21, Align::Center, false)]), || {
                let at = |n| sh.caret_in(text, 14.0, 400, Some(200.0), n);
                assert!((at(0).x - x(0.0, 0.0)).abs() < 1.0 && (at(7).x - x(200.0, 0.0)).abs() < 1.0, "{tag} {:?} {:?}", at(0), at(7));
                let (_, high) = sh.measure(text, 14.0, 400, Some(200.0));
                let ys: Vec<f32> = [0, 4, 7, 12, 13].map(|n| at(n).y).to_vec();
                assert!(ys.windows(2).all(|y| y[1] > y[0] + 10.0) && high > ys[4] + 10.0 && high < ys[4] + 30.0, "{tag} {ys:?} {high}");
                for n in 0..text.chars().count() {
                    let c = at(n);
                    assert!(sh.char_in(text, 14.0, 400, Some(200.0), (c.x, c.cy())).abs_diff(n) <= 1, "{tag} {n}");
                }
                let [(13, r)] = sh.pictures_in(text, 14.0, 400, Some(200.0))[..] else { panic!("one picture") };
                assert!((r.w, r.h) == (20.0, 10.0) && r.x > 40.0 && r.right() < 160.0 && r.y > ys[4] - 1.0, "{tag} {r:?}");
                // One layout for all, and each range gets the same as by itself.
                let all = sh.marks_of(text, 14.0, 400, Some(200.0), &[(0, 2), (2, 10), (12, 12), (14, 21)]);
                let one =
                    [(0, 2), (2, 10), (12, 12), (14, 21)].iter().enumerate().flat_map(|(n, r)| sh.marks_in(text, 14.0, 400, Some(200.0), *r).into_iter().map(move |m| (n, m))).collect::<Vec<_>>();
                assert!(all == one && all.iter().filter(|m| m.0 == 1).count() == 3, "{tag} {all:?}");
                assert!(!sh.backwards_at(text, 5) && sh.backwards_at(text, 8) && !sh.backwards_at(text, 15));
            });
        }
    }
}
