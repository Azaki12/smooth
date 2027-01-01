//! A text with its looks on the screen: what is written in a snippet, and what was copied.
use crate::pictures;
use crate::ui::Ui;
use smooth_compose::painter::{Align, Span};
use smooth_compose::Bitmap;
use smooth_core::color::{rgb, Color};
use smooth_core::i18n::backwards;
use smooth_core::rich::{Change, Look, Not, Rich, Seen, PICTURE};
use smooth_core::wear::{plain_sides, Edge, Side};
use smooth_core::Rect;
use smooth_platform::image::Pixels;
use smooth_platform::vault::Vault;
use smooth_platform::{image, util};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

/// The typeface where a text names none.
pub const FACE: &str = "Segoe UI";
/// What it lies on. Looks are made for white paper, whatever the colours of this program.
pub const PAPER: Color = Color::WHITE;
pub const INK: Color = rgb(0x1a1b1f);
/// Larger pictures are made smaller for the screen.
const SIDE: u32 = 1200;
/// So many points all pictures of one text may have together. Those after that are not drawn, but they go on with the text.
const POINTS: u64 = 100_000_000;
/// More than that with all its pictures is not worth keeping for one text.
const MOST: usize = 40 << 20;

type File = Arc<Vec<u8>>;
/// The looks of a text with everything that takes its time already done, which is for a thread to do.
pub struct Ready {
    rich: Rich,
    faces: Vec<(File, Option<Pixels>)>,
}
impl Ready {
    pub fn of(rich: Rich) -> Ready {
        let faces = decoded((0..rich.pictures()).filter_map(|n| rich.picture(n)));
        Ready { rich, faces }
    }
}
fn decoded<'a>(files: impl Iterator<Item = &'a File>) -> Vec<(File, Option<Pixels>)> {
    let mut left = POINTS;
    let mut face = |b: &File| {
        left = left.checked_sub(image::points(b)?)?;
        image::decode(b, SIDE).ok()
    };
    files.map(|b| (b.clone(), face(b))).collect()
}

#[derive(Clone, Default)]
pub struct Sheet {
    pub rich: Option<Rc<Rich>>,
    seen: Rc<Seen>,
    /// The pictures as they are drawn. One that was taken out may come back.
    faces: Vec<(File, Option<Rc<Bitmap>>)>,
    /// How the next letters are to look, once they are written.
    pub next: Vec<Change>,
    /// The letters as they were when its looks were asked for, which are not there yet.
    pub waits: Option<Rc<str>>,
}
impl Sheet {
    pub fn of(rich: Option<Rc<Rich>>) -> Sheet {
        let mut s = Sheet::default();
        s.set(rich);
        s
    }
    pub fn from(r: Ready) -> Sheet {
        let mut s = Sheet::default();
        s.learn(r.faces);
        s.set(Some(Rc::new(r.rich)));
        s
    }
    fn learn(&mut self, faces: Vec<(File, Option<Pixels>)>) {
        self.faces.extend(faces.into_iter().map(|(b, p)| (b, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)))));
    }
    /// Something of that one comes into this one, with its pictures.
    pub fn meet(&mut self, other: &Sheet) {
        self.faces.extend(other.faces.iter().cloned());
    }
    fn known(&self, b: &File) -> Option<&Option<Rc<Bitmap>>> {
        self.faces.iter().find(|f| Arc::ptr_eq(&f.0, b)).map(|f| &f.1)
    }
    pub fn set(&mut self, rich: Option<Rc<Rich>>) {
        if let Some(r) = &rich {
            let new = decoded((0..r.pictures()).filter_map(|n| r.picture(n)).filter(|b| self.known(b).is_none()));
            self.learn(new);
        }
        self.seen = Rc::new(rich.as_ref().map(|r| r.seen()).unwrap_or_default());
        self.rich = rich;
    }
    pub fn text(&self) -> &str {
        &self.seen.text
    }
    /// The looks for a page that wide. `open`: so many letters are being composed at that place, and are no part of it yet.
    pub fn spans(&self, wide: f32, open: Option<(usize, usize)>) -> Rc<Vec<Span>> {
        self.spans_to(wide, open, usize::MAX)
    }
    /// Those of the letters before `end`.
    fn spans_to(&self, wide: f32, open: Option<(usize, usize)>, end: usize) -> Rc<Vec<Span>> {
        let (place, more) = open.unwrap_or((usize::MAX, 0));
        // They look like what is before them.
        let moved = |n: usize| if n >= place { n + more } else { n };
        let mut v: Vec<Span> = self.seen.looks.iter().take_while(|l| l.0 < end).map(|(a, b, l)| Span { from: if *a == 0 { 0 } else { moved(*a) }, to: moved(*b), ..span(l) }).collect();
        for (at, which, w, h) in self.seen.pictures.iter().take_while(|p| p.0 < end) {
            let own = which.and_then(|n| self.picture(n)).map(|b| (b.w as f32, b.h as f32));
            let (w, h) = match (*w, *h, own) {
                (Some(w), Some(h), _) => (w, h),
                (Some(w), None, Some(o)) => (w, w * o.1 / o.0.max(1.0)),
                (None, Some(h), Some(o)) => (h * o.0 / o.1.max(1.0), h),
                (None, None, Some(o)) => o,
                _ => (22.0, 22.0),
            };
            let k = ((wide - 4.0).max(20.0) / w.max(1.0)).min(1.0);
            let at = moved(*at);
            v.push(Span { from: at, to: at + 1, picture: Some(((w * k).max(1.0), (h * k).max(1.0))), ..Default::default() });
        }
        // A line begins where it did, also with something composed at its beginning.
        let after = |n: usize| if n > place { n + more } else { n };
        v.extend(self.seen.sides(backwards()).into_iter().take_while(|s| s.from < end.max(1)).map(|s| side(Side { from: after(s.from), to: after(s.to), ..s })));
        Rc::new(v)
    }
    /// What lies behind some letters. Words beside each other on the same colour lie on one piece of it.
    pub fn backs(&self) -> Vec<(usize, usize, Color)> {
        let mut out: Vec<(usize, usize, Color)> = vec![];
        for (a, b, l) in self.seen.looks.iter() {
            let Some(c) = l.back.filter(|c| *c != PAPER) else { continue };
            match out.last_mut().filter(|o| o.1 == *a && o.2 == c) {
                Some(o) => o.1 = *b,
                None => out.push((*a, *b, c)),
            }
        }
        out
    }
    fn picture(&self, n: usize) -> Option<Rc<Bitmap>> {
        self.known(self.rich.as_ref()?.picture(n)?)?.clone()
    }
    pub fn face(&self, at: usize) -> Option<Rc<Bitmap>> {
        self.picture(self.seen.pictures.iter().find(|p| p.0 == at)?.1?)
    }
    /// The colours behind a text that is laid out like that.
    pub fn behind(&self, ui: &Ui, text: &str, (size, weight): (f32, u16), a: Rect) {
        let end = text.chars().count();
        let backs: Vec<_> = self.backs().into_iter().take_while(|b| b.0 < end).collect();
        let places: Vec<_> = backs.iter().map(|b| (b.0, b.1)).collect();
        for (n, m) in ui.p.shared().marks_of(text, size, weight, Some(a.w), &places) {
            ui.p.fill(m.offset(a.x, a.y), 0.0, backs[n].2);
        }
    }
    /// The whole of it to look at.
    pub fn show(&self, ui: &mut Ui, a: Rect) {
        let sh = ui.p.shared();
        let end = fits(self.text(), a);
        let text = &self.text()[..self.text().char_indices().nth(end).map_or(self.text().len(), |c| c.0)];
        sh.in_family(FACE, || {
            sh.in_spans(&self.spans_to(a.w, None, end), || {
                self.behind(ui, text, (14.0, 400), a);
                ui.lines(text, a, 14.0, 400, INK);
                self.album(ui, text, a);
            })
        });
    }
    /// The pictures among the letters.
    pub fn album(&self, ui: &Ui, text: &str, a: Rect) {
        for (at, r) in ui.p.shared().pictures_in(text, 14.0, 400, Some(a.w)) {
            let r = r.offset(a.x, a.y);
            // The place may be another one while something is being composed.
            let n = text.chars().take(at).filter(|c| *c == PICTURE).count();
            match self.seen.pictures.get(n).and_then(|p| self.face(p.0)) {
                Some(b) => ui.p.image_fit(&b, r, 1.0),
                None => ui.p.icon(crate::ui::g::PICTURE, r, r.h.min(18.0), INK.alpha(0.45)),
            }
        }
    }
}
/// So many letters of a text can be seen there at most, in the smallest size there is.
fn fits(text: &str, a: Rect) -> usize {
    let (most, lines) = ((a.w * a.h / 16.0) as usize, (a.h / 7.0) as usize + 1);
    text.chars().enumerate().filter(|c| c.1 == '\n').nth(lines - 1).map_or_else(|| text.chars().take(most).count(), |c| c.0.min(most))
}
fn side(s: Side) -> Span {
    let at = match s.edge {
        Edge::Left => Align::Left,
        Edge::Centre => Align::Center,
        Edge::Right => Align::Right,
    };
    Span { from: s.from, to: s.to, side: Some((at, s.rtl)), ..Default::default() }
}
/// For a text without looks: each paragraph begins on the side its letters do, whatever the language of this program.
pub fn plain(text: &str) -> Rc<Vec<Span>> {
    Rc::new(plain_sides(text, backwards()).into_iter().map(side).collect())
}
fn span(l: &Look) -> Span {
    let on = l.back.unwrap_or(PAPER);
    // White letters on something that is not shown here would not be seen.
    let ink = l.colour.unwrap_or(INK);
    let ink = if ink.contrast(on) < 1.25 { ink.mix(if on.luminance() > 0.5 { INK } else { PAPER }, 0.55) } else { ink };
    Span {
        size: (l.size * 4.0 / 3.0).clamp(7.0, 72.0),
        bold: l.bold,
        italic: l.italic,
        under: l.under,
        strike: l.strike,
        family: if l.family.is_empty() { FACE.into() } else { l.family.clone() },
        colour: Some(ink),
        ..Default::default()
    }
}

/// Keep the looks of a text. They get their name from what is in them. Gives back how heavy they are too.
pub fn keep(v: &Vault, r: &Rich) -> Option<(String, u64)> {
    let t = r.pack();
    if t.len() > MOST {
        return None;
    }
    let id = util::sha256(t.as_bytes()).get(..16)?.to_string();
    v.write(&pictures::label(&id), t.as_bytes()).ok()?;
    Some((id, t.len() as u64))
}
pub fn load(v: &Vault, id: &str) -> Option<Rich> {
    if !smooth_core::stash::own_picture(id) {
        return None;
    }
    Rich::unpack(&String::from_utf8(v.read(&pictures::label(id)).ok()??).ok()?)
}
/// What another program has copied. `program`: which one.
pub fn read(html: &str, program: &str) -> Result<Rich, Not> {
    let office = office(program);
    Rich::take(html, |src| office.then(|| left_there(src)).flatten())
}
/// Those that put the pictures of a text into files beside it. From any other program such an address is a try to get at something.
fn office(program: &str) -> bool {
    let p = program.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
    ["winword.exe", "outlook.exe", "excel.exe", "powerpnt.exe", "onenote.exe", "soffice.bin", "soffice.exe", "wps.exe"].contains(&p.as_str())
}
/// What is in a picture it has just left in the folder for such things, and nowhere else.
fn left_there(src: &str) -> Option<Vec<u8>> {
    let path = local(src)?;
    let here = std::fs::canonicalize(&path).ok()?;
    let ours = std::fs::canonicalize(std::env::temp_dir()).ok()?;
    let m = here.metadata().ok()?;
    (here.starts_with(ours) && m.is_file() && m.len() < 8 << 20).then(|| std::fs::read(&here).ok()).flatten()
}
/// `file:///C:/x%20y.png` as a path on this computer. Not one on another: asking there tells it who is asking.
fn local(src: &str) -> Option<String> {
    let s = src.get(..5).filter(|s| s.eq_ignore_ascii_case("file:")).map(|_| &src[5..])?;
    let s = s.trim_start_matches(['/', '\\']);
    let b = s.as_bytes();
    if b.len() < 4 || !b[0].is_ascii_alphabetic() || b[1] != b':' || !matches!(b[2], b'/' | b'\\') {
        return None;
    }
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    let p = String::from_utf8(out).ok()?.replace('/', "\\");
    Path::new(&p).is_absolute().then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_pictures_an_office_program_left_for_this() {
        let dir = std::env::temp_dir().join(format!("clip left {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("image001.png");
        std::fs::write(&f, b"\x89PNG and so on").unwrap();
        let src = format!("file:///{}", f.to_string_lossy().replace('\\', "/").replace(' ', "%20"));
        let html = format!("a<img src=\"{src}\">");
        assert_eq!(read(&html, r"C:\Office16\OUTLOOK.EXE").unwrap().pictures(), 1);
        assert_eq!(read(&html, r"C:\Browser\chrome.exe").unwrap().text(), "a");
        let _ = std::fs::remove_dir_all(dir);
        for no in [r"file://server/share/x.png", r"file:\\server\x.png", "C:/x.png", "file:///etc/x", "file:///C:/Windows/System32/oobe/images/background.bmp"] {
            assert_eq!(left_there(no), None, "{no}");
        }
    }
    #[test]
    fn a_preview_lays_out_what_can_be_seen() {
        let a = Rect { x: 0.0, y: 0.0, w: 160.0, h: 70.0 };
        assert_eq!((fits("one\ntwo", a), fits(&"x".repeat(9999), a), fits(&"x\n".repeat(99), a)), (7, 700, 21));
        let s = Sheet::of(Rich::read("<p style='background:#111'><b>a</b><i>b</i></p><p><span style='background:#222'>c</span><span style='background:#333'>d</span>e</p>", |_| None).map(Rc::new));
        assert_eq!(s.backs().iter().map(|b| (b.0, b.1)).collect::<Vec<_>>(), [(0, 2), (2, 4), (4, 5)]);
    }
    #[test]
    fn what_was_read_elsewhere_is_not_read_again() {
        let _com = crate::render::studio();
        let png = image::png(&Pixels { w: 2, h: 2, bgra: vec![255; 16] }).unwrap();
        assert_eq!((image::points(&png), image::points(b"no picture")), (Some(4), None));
        let r = Rich::read("a<img src='cid:x'>", |_| Some(png.clone())).unwrap();
        let mut s = Sheet::from(Ready::of(r.clone()));
        let face = s.face(1).unwrap();
        // It is the same one after it was taken out and put back.
        s.set(Some(Rc::new(r.part(0, 1))));
        s.set(None);
        s.set(Some(Rc::new(r)));
        assert!(Rc::ptr_eq(&face, &s.face(1).unwrap()) && s.faces.len() == 1);
    }
    #[test]
    fn they_are_kept_and_found_again() {
        let dir = std::env::temp_dir().join(format!("smooth-sheet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let v = Vault::at(dir.join("new"), dir.join("old"), b"test".to_vec());
        let r = Rich::read("<b>signed</b>", |_| None).unwrap();
        let (id, bytes) = keep(&v, &r).unwrap();
        assert!(smooth_core::stash::own_picture(&id) && load(&v, &id).unwrap() == r && bytes > 20);
        assert_eq!(keep(&v, &r), Some((id, bytes)));
        assert!(load(&v, "../../x").is_none() && load(&v, "00000000000000ff").is_none());
        v.destroy();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
