//! A text with its looks on the screen: what is written in a snippet, and what was copied.
use crate::pictures;
use crate::ui::Ui;
use smooth_compose::painter::Span;
use smooth_compose::Bitmap;
use smooth_core::color::{rgb, Color};
use smooth_core::rich::{Change, Look, Rich, Seen, PICTURE};
use smooth_core::Rect;
use smooth_platform::vault::Vault;
use smooth_platform::{clipboard, image, util};
use std::path::Path;
use std::rc::Rc;

/// The typeface where a text names none.
pub const FACE: &str = "Segoe UI";
/// What it lies on. Looks are made for white paper, whatever the colours of this program.
pub const PAPER: Color = Color::WHITE;
pub const INK: Color = rgb(0x1a1b1f);
/// Larger pictures are made smaller for the screen.
const SIDE: u32 = 1200;
/// More than that with all its pictures is not worth keeping for one text.
const MOST: usize = 14 << 20;

#[derive(Clone, Default)]
pub struct Sheet {
    pub rich: Option<Rc<Rich>>,
    seen: Rc<Seen>,
    faces: Vec<Option<Rc<Bitmap>>>,
    /// How the next letters are to look, once they are written.
    pub next: Vec<Change>,
}
impl Sheet {
    pub fn of(rich: Option<Rc<Rich>>) -> Sheet {
        let mut s = Sheet::default();
        s.set(rich);
        s
    }
    pub fn set(&mut self, rich: Option<Rc<Rich>>) {
        let face = |r: &Rich, n| image::decode(r.picture(n)?, SIDE).ok().map(|p| Bitmap::new(p.w, p.h, p.bgra));
        self.faces = rich
            .iter()
            .flat_map(|r| {
                // Those that were there before need not be read again.
                let was = &self.rich;
                let old = |n: usize| was.as_ref().filter(|w| w.picture(n).zip(r.picture(n)).is_some_and(|(a, b)| std::sync::Arc::ptr_eq(a, b))).and_then(|_| self.faces.get(n).cloned());
                (0..r.pictures()).map(|n| old(n).unwrap_or_else(|| face(r, n))).collect::<Vec<_>>()
            })
            .collect();
        self.seen = Rc::new(rich.as_ref().map(|r| r.seen()).unwrap_or_default());
        self.rich = rich;
    }
    pub fn text(&self) -> &str {
        &self.seen.text
    }
    /// The looks for a page that wide. `open`: so many letters are being composed at that place, and are no part of it yet.
    pub fn spans(&self, wide: f32, open: Option<(usize, usize)>) -> Rc<Vec<Span>> {
        let (place, more) = open.unwrap_or((usize::MAX, 0));
        // They look like what is before them.
        let moved = |n: usize| if n >= place { n + more } else { n };
        let mut v: Vec<Span> = self.seen.looks.iter().map(|(a, b, l)| Span { from: if *a == 0 { 0 } else { moved(*a) }, to: moved(*b), ..span(l) }).collect();
        for (at, which, w, h) in &self.seen.pictures {
            let own = which.and_then(|n| self.faces.get(n)?.as_ref()).map(|b| (b.w as f32, b.h as f32));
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
        Rc::new(v)
    }
    /// What lies behind some letters.
    pub fn backs(&self) -> impl Iterator<Item = (usize, usize, Color)> + '_ {
        self.seen.looks.iter().filter_map(|(a, b, l)| Some((*a, *b, l.back.filter(|c| *c != PAPER)?)))
    }
    pub fn face(&self, at: usize) -> Option<Rc<Bitmap>> {
        let n = self.seen.pictures.iter().find(|p| p.0 == at)?.1?;
        self.faces.get(n)?.clone()
    }
    /// The whole of it to look at.
    pub fn show(&self, ui: &mut Ui, a: Rect) {
        let sh = ui.p.shared();
        let text = self.text();
        sh.in_family(FACE, || {
            sh.in_spans(&self.spans(a.w, None), || {
                for (from, to, c) in self.backs() {
                    for m in sh.marks_in(text, 14.0, 400, Some(a.w), (from, to)) {
                        ui.p.fill(m.offset(a.x, a.y), 0.0, c);
                    }
                }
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

/// Keep the looks of a text. They get their name from what is in them.
pub fn keep(v: &Vault, r: &Rich) -> Option<String> {
    let t = r.pack();
    if t.len() > MOST {
        return None;
    }
    let id = util::sha256(t.as_bytes()).get(..16)?.to_string();
    v.write(&pictures::label(&id), t.as_bytes()).ok()?;
    Some(id)
}
pub fn load(v: &Vault, id: &str) -> Option<Rich> {
    if !smooth_core::stash::own_picture(id) {
        return None;
    }
    Rich::unpack(&String::from_utf8(v.read(&pictures::label(id)).ok()??).ok()?)
}
/// What another program has copied. `program`: which one.
pub fn read(html: &str, program: &str) -> Option<Rich> {
    let office = office(program);
    Rich::read(html, |src| office.then(|| left_there(src)).flatten())
}
/// The program that has copied last.
pub fn from_clipboard(html: &str) -> Option<Rich> {
    read(html, &clipboard::owner_program().unwrap_or_default())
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
    fn they_are_kept_and_found_again() {
        let dir = std::env::temp_dir().join(format!("smooth-sheet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let v = Vault::at(dir.join("new"), dir.join("old"), b"test".to_vec());
        let r = Rich::read("<b>signed</b>", |_| None).unwrap();
        let id = keep(&v, &r).unwrap();
        assert!(smooth_core::stash::own_picture(&id) && load(&v, &id).unwrap() == r);
        assert_eq!(keep(&v, &r).as_ref(), Some(&id));
        assert!(load(&v, "../../x").is_none() && load(&v, "00000000000000ff").is_none());
        v.destroy();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
