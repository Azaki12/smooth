//! The words in a picture, with the recognition that is part of Windows. It works on this computer alone.
use crate::image::Pixels;
use windows::core::*;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

/// Letters of programs are small. Up to this size a picture is looked at twice as large, which makes for far fewer mistakes.
const SMALL: u32 = 2600;

/// `None`: Windows cannot read any language here. An empty text: there are no words in it. Slow; for a worker thread.
pub fn read(p: &Pixels) -> Option<String> {
    let p = fit(p, OcrEngine::MaxImageDimension().unwrap_or(2600));
    let mut engines = engines();
    // Each reads only its own script, and makes words up from others. Letters as in English can be read by most.
    let first = engines.iter().position(|e| e.0 == Script::Latin).unwrap_or(0);
    let mut all = vec![];
    if !engines.is_empty() {
        let (script, e) = engines.remove(first);
        all.push((script, lines(&e, &p).ok()));
    }
    for (script, e) in engines {
        // One for letters as in English is enough.
        if all.iter().all(|a| a.0 != script) {
            all.push((script, lines(&e, &p).ok()));
        }
    }
    let read: Vec<(Script, Vec<Line>)> = all.into_iter().filter_map(|(s, l)| Some((s, l?))).collect();
    (!read.is_empty()).then(|| together(read).join("\r\n"))
}
/// For the languages Windows can read here, those of the user first.
fn engines() -> Vec<(Script, OcrEngine)> {
    let tag = |e: &OcrEngine| e.RecognizerLanguage().and_then(|l| l.LanguageTag()).map(|t| t.to_string_lossy()).unwrap_or_default();
    let mut out: Vec<OcrEngine> = OcrEngine::TryCreateFromUserProfileLanguages().into_iter().collect();
    if let Ok(all) = OcrEngine::AvailableRecognizerLanguages() {
        out.extend(all.into_iter().filter_map(|l| OcrEngine::TryCreateFromLanguage(&l).ok()));
    }
    out.into_iter().map(|e| (Script::of(&tag(&e)), e)).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Script {
    Latin,
    Arabic,
    Hebrew,
    Cyrillic,
    Greek,
    /// Chinese and Japanese.
    Han,
    Korean,
}
impl Script {
    fn of(tag: &str) -> Script {
        let tag = tag.to_lowercase();
        match tag.split('-').next().unwrap_or("") {
            _ if tag.contains("latn") => Script::Latin,
            "ar" | "fa" | "ur" | "ug" => Script::Arabic,
            "he" => Script::Hebrew,
            "ru" | "uk" | "bg" | "be" | "mk" | "sr" | "kk" | "mn" => Script::Cyrillic,
            "el" => Script::Greek,
            "zh" | "ja" => Script::Han,
            "ko" => Script::Korean,
            _ => Script::Latin,
        }
    }
    /// Letters that only this one has. Many of the Cyrillic and the Greek ones look the same as others.
    fn own(self, c: char) -> bool {
        match self {
            Script::Latin => c.is_ascii_alphabetic(),
            Script::Arabic => matches!(c as u32, 0x620..=0x64a | 0x671..=0x6d3 | 0xfb50..=0xfdff | 0xfe70..=0xfefc),
            Script::Hebrew => matches!(c as u32, 0x5d0..=0x5ea),
            Script::Cyrillic => c.to_lowercase().any(|c| "бвгґдђжзийлљнњптћфцчџшщъыьэюяєї".contains(c)),
            Script::Greek => c.to_lowercase().any(|c| "αβγδεζηθλμξπρςσφχψω".contains(c)),
            Script::Han => matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x3ffff),
            Script::Korean => matches!(c as u32, 0xac00..=0xd7a3 | 0x1100..=0x11ff | 0x3130..=0x318f),
        }
    }
    /// Whether a line is really written in it.
    fn has(self, text: &str) -> bool {
        let letters = text.chars().filter(|c| c.is_alphabetic()).count();
        let own = text.chars().filter(|c| self.own(*c)).count();
        own >= 2 && own * 3 >= letters
    }
}
/// A line of the picture, and where it is.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    text: String,
    at: smooth_core::Rect,
}
/// What the first one has read, with the lines in place that another one knows better.
fn together(read: Vec<(Script, Vec<Line>)>) -> Vec<String> {
    let mut read = read.into_iter();
    let mut out = read.next().map(|r| r.1).unwrap_or_default();
    let mut mixed = false;
    let mut better: Vec<Line> = vec![];
    for (script, lines) in read {
        better.extend(lines.into_iter().filter(|l| script.has(&l.text)));
    }
    let over = |a: &Line, b: &Line| {
        let part = |a0: f32, a1: f32, b0: f32, b1: f32| (a1.min(b1) - a0.max(b0)) / (a1 - a0).min(b1 - b0).max(1.0);
        part(a.at.y, a.at.bottom(), b.at.y, b.at.bottom()) > 0.4 && part(a.at.x, a.at.right(), b.at.x, b.at.right()) > 0.2
    };
    for l in better {
        out.retain(|o| !over(o, &l));
        out.push(l);
        mixed = true;
    }
    if mixed {
        // Otherwise the order stays, which is right for columns too.
        out.sort_by(|a, b| a.at.y.total_cmp(&b.at.y));
    }
    out.into_iter().map(|l| l.text).collect()
}
fn lines(engine: &OcrEngine, p: &Pixels) -> Result<Vec<Line>> {
    let w = DataWriter::new()?;
    w.WriteBytes(&p.bgra)?;
    let b = SoftwareBitmap::CreateCopyFromBuffer(&w.DetachBuffer()?, BitmapPixelFormat::Bgra8, p.w as i32, p.h as i32)?;
    let mut out = vec![];
    for l in engine.RecognizeAsync(&b)?.join()?.Lines()? {
        let mut words = vec![];
        for w in l.Words()? {
            let r = w.BoundingRect()?;
            words.push((w.Text()?.to_string_lossy(), smooth_core::rect(r.X, r.Y, r.Width, r.Height)));
        }
        let Some(at) = words.iter().map(|w| w.1).reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            smooth_core::rect(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
        }) else {
            continue;
        };
        let text = l.Text()?.to_string_lossy();
        let text = if Script::Arabic.has(&text) || Script::Hebrew.has(&text) { from_the_right(words.into_iter().map(|w| (w.0, w.1.x)).collect()) } else { close_up(&text) };
        out.push(Line { text, at });
    }
    Ok(out)
}
/// Windows gives the words of a line as they stand from left to right. Arabic and Hebrew begin at the right, and only what is
/// written in other letters, or numbers, goes the other way in between.
fn from_the_right(mut words: Vec<(String, f32)>) -> String {
    words.sort_by(|a, b| b.1.total_cmp(&a.1));
    let words: Vec<String> = words.into_iter().map(|w| w.0).collect();
    let turned = |w: &String| w.chars().any(|c| Script::Arabic.own(c) || Script::Hebrew.own(c));
    words.chunk_by(|a, b| turned(a) == turned(b)).flat_map(|part| if turned(&part[0]) { part.to_vec() } else { part.iter().rev().cloned().collect() }).collect::<Vec<_>>().join(" ")
}
/// The size it is read best in, and never larger than Windows takes.
fn fit(p: &Pixels, most: u32) -> Pixels {
    let long = p.w.max(p.h).max(1);
    if long > most {
        return p.shrink((p.w as u64 * most as u64 / long as u64) as u32, (p.h as u64 * most as u64 / long as u64) as u32);
    }
    if long > SMALL.min(most / 2) {
        return p.clone();
    }
    twice(p)
}
fn twice(p: &Pixels) -> Pixels {
    let (w, h) = (p.w as usize, p.h as usize);
    let mut bgra = vec![0u8; w * h * 16];
    let at = |x: usize, y: usize, c: usize| p.bgra[(y.min(h - 1) * w + x.min(w - 1)) * 4 + c] as u32;
    for y in 0..h * 2 {
        for x in 0..w * 2 {
            let (x0, y0, x1, y1) = (x / 2, y / 2, x.div_ceil(2), y.div_ceil(2));
            for c in 0..4 {
                bgra[(y * w * 2 + x) * 4 + c] = ((at(x0, y0, c) + at(x1, y0, c) + at(x0, y1, c) + at(x1, y1, c)) / 4) as u8;
            }
        }
    }
    Pixels { w: p.w * 2, h: p.h * 2, bgra }
}
/// Windows puts a space after every character of Chinese and Japanese, where there is none.
fn close_up(line: &str) -> String {
    let dense = |c: Option<&char>| c.is_some_and(|c| matches!(*c as u32, 0x3000..=0x30ff | 0x31f0..=0x31ff | 0x3400..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xff9f | 0x20000..=0x3ffff));
    let all: Vec<char> = line.trim().chars().collect();
    (0..all.len()).filter(|&i| !(all[i] == ' ' && dense(all[..i].last()) && dense(all.get(i + 1)))).map(|i| all[i]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::*;

    /// Black words on white, as a program would draw them.
    fn drawn(text: &str, size: i32) -> Pixels {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let screen = GetDC(None);
            let b = CreateCompatibleBitmap(screen, 700, 120);
            ReleaseDC(None, screen);
            let was = SelectObject(dc, b.into());
            let font = CreateFontW(-size, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
            let old = SelectObject(dc, font.into());
            let mut r = RECT { left: 0, top: 0, right: 700, bottom: 120 };
            FillRect(dc, &r, HBRUSH(GetStockObject(WHITE_BRUSH).0));
            r.left = 20;
            r.top = 20;
            DrawTextW(dc, &mut text.encode_utf16().collect::<Vec<_>>(), &mut r, DT_LEFT);
            SelectObject(dc, old);
            SelectObject(dc, was);
            let _ = DeleteObject(font.into());
            let _ = DeleteDC(dc);
            let p = crate::image::from_hbitmap(b).unwrap();
            let _ = DeleteObject(b.into());
            p
        }
    }
    #[test]
    fn reads_what_is_written_in_a_picture() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let Some(t) = read(&drawn("The boat leaves at 8:30\nfrom the second pier", 13)) else {
            return eprintln!("no language to read here");
        };
        assert_eq!(t, "The boat leaves at 8:30\r\nfrom the second pier");
        let blank = Pixels { w: 60, h: 60, bgra: vec![255; 60 * 60 * 4] };
        assert_eq!(read(&blank).as_deref(), Some(""));
        assert_eq!(read(&Pixels { w: 1, h: 1, bgra: vec![255; 4] }).as_deref(), Some(""), "nothing that small makes it fail");
    }
    /// Windows of this computer may not have it, so nothing may fail without.
    #[test]
    fn reads_arabic_beside_english() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        if !engines().iter().any(|e| e.0 == Script::Arabic) {
            return eprintln!("no Arabic to read here");
        }
        assert_eq!(read(&drawn("مرحبا بالعالم", 22)).as_deref(), Some("مرحبا بالعالم"));
        let both = read(&drawn("The boat leaves at 8:30\nمرحبا بالعالم", 22)).unwrap();
        assert_eq!(both, "The boat leaves at 8:30\r\nمرحبا بالعالم");
    }
    #[test]
    fn the_one_who_knows_the_letters_is_believed() {
        let line = |text: &str, y: f32| Line { text: text.into(), at: smooth_core::rect(10.0, y, 200.0, 20.0) };
        let latin = vec![line("Total 12", 0.0), line("e_lls-ll", 30.0), line("End", 60.0)];
        let arabic = vec![line("Tota1 I2", 1.0), line("مرحبا", 31.0), line("Enb", 61.0)];
        assert_eq!(together(vec![(Script::Latin, latin.clone()), (Script::Arabic, arabic)]), ["Total 12", "مرحبا", "End"]);
        let columns = vec![line("left", 40.0), line("right", 0.0)];
        assert_eq!(together(vec![(Script::Latin, columns), (Script::Arabic, vec![])]), ["left", "right"], "nothing better, so nothing moves");
        // English that looks Cyrillic stays English.
        assert_eq!(together(vec![(Script::Latin, latin), (Script::Cyrillic, vec![line("Тоtа1 12", 0.0), line("Еnо", 60.0)])]), ["Total 12", "e_lls-ll", "End"]);
        assert!(Script::Cyrillic.has("Привет, мир") && Script::Han.has("船は八時に") && Script::Greek.has("Καλημέρα") && !Script::Latin.has("8:30"));
        assert_eq!((Script::of("sr-Latn-RS"), Script::of("ar-SA"), Script::of("zh-Hans-CN"), Script::of("de-DE")), (Script::Latin, Script::Arabic, Script::Han, Script::Latin));
        assert!(together(vec![]).is_empty());
    }
    #[test]
    fn words_from_right_to_left_keep_their_order() {
        let at = |w: &[&str]| from_the_right(w.iter().enumerate().map(|(i, w)| (w.to_string(), i as f32)).collect());
        assert_eq!(at(&["بالعالم", "مرحبا"]), "مرحبا بالعالم");
        assert_eq!(at(&["الآن", "Visual", "Studio", "افتح"]), "افتح Visual Studio الآن");
        assert_eq!(at(&[]), "");
    }
    #[test]
    fn a_picture_is_brought_to_a_size_that_can_be_read() {
        let of = |w, h, most| {
            let p = fit(&Pixels { w, h, bgra: vec![7; (w * h * 4) as usize] }, most);
            assert!(p.bgra.len() == (p.w * p.h * 4) as usize && p.bgra.iter().all(|b| *b == 7));
            (p.w, p.h)
        };
        assert_eq!([of(300, 20, 10_000), of(3000, 20, 10_000), of(3000, 20, 1500), of(1000, 10, 1500)], [(600, 40), (3000, 20), (1500, 10), (1000, 10)]);
    }
    #[test]
    fn only_languages_without_spaces_lose_them() {
        assert_eq!(close_up("船 は 八 時 に 出 ま す 。 Pier 2 から"), "船は八時に出ます。 Pier 2 から");
        assert_eq!(close_up(" The boat 8 : 30 "), "The boat 8 : 30");
        assert_eq!(close_up("배는 여덟 시에"), "배는 여덟 시에");
    }
}
