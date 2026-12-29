//! The words in a picture, with the recognition that is part of Windows. It works on this computer alone.
use crate::image::Pixels;
use smooth_core::written::{Line, Word, Written};
use std::borrow::Cow;
use windows::core::*;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

/// Letters of programs are small. Up to this size a picture is looked at twice as large, which makes for far fewer mistakes.
const SMALL: u32 = 2600;

/// `None`: Windows cannot read any language here. Nothing in it: there are no words. Slow; for a worker thread.
pub fn read(p: &Pixels) -> Option<Written> {
    let most = OcrEngine::MaxImageDimension().unwrap_or(2600);
    let (w, h) = (p.w as f32, p.h as f32);
    let p = on_paper(p);
    // A long one is read piece by piece, because letters that are made smaller cannot be read any more.
    let p = if p.w > most { &fit(&p, most) } else { &*p };
    let pieces: Vec<(u32, u32)> = pieces(p.h, if p.h > most { most / 2 } else { most });
    let mut engines = engines();
    // Each reads only its own script, and makes words up from others. Letters as in English can be read by most.
    let first = engines.iter().position(|e| e.0 == Script::Latin).unwrap_or(0);
    let mut all = vec![];
    if !engines.is_empty() {
        let (script, e) = engines.remove(first);
        all.push((script, all_lines(&e, p, &pieces, most)));
    }
    for (script, e) in engines {
        // One for letters as in English is enough.
        if all.iter().all(|a| a.0 != script) {
            all.push((script, all_lines(&e, p, &pieces, most)));
        }
    }
    let read: Vec<(Script, Vec<Line>)> = all.into_iter().filter_map(|(s, l)| Some((s, l?))).collect();
    let k = w / p.w.max(1) as f32;
    (!read.is_empty()).then(|| Written { w, h, lines: together(read).into_iter().map(|l| moved(l, k, 0.0)).collect() })
}
/// Whatever is clear in a picture counts as black, and black letters are gone on that. So it is laid on white, or on black if what is
/// seen of it is light.
fn on_paper(p: &Pixels) -> Cow<'_, Pixels> {
    let points = || p.bgra.as_chunks::<4>().0.iter();
    if points().all(|c| c[3] == 255) {
        return Cow::Borrowed(p);
    }
    let (light, seen) = points().fold((0u64, 0u64), |(l, s), c| (l + (c[0] as u64 + 6 * c[1] as u64 + 3 * c[2] as u64) / 10, s + c[3] as u64));
    let paper = if light * 2 > seen { 0 } else { 255 };
    let bgra = points().flat_map(|c| [c[0], c[1], c[2], 255].map(|v| (v as u32 + paper * (255 - c[3] as u32) / 255).min(255) as u8)).collect();
    Cow::Owned(Pixels { w: p.w, h: p.h, bgra })
}
/// By how much two pieces of a long picture overlap. Every line that is not taller is whole in one of them.
const SEAM: u32 = 240;
/// Where the pieces of a long picture begin and end.
fn pieces(h: u32, tall: u32) -> Vec<(u32, u32)> {
    let step = tall.saturating_sub(SEAM).max(1);
    let mut out = vec![(0, h.min(tall))];
    while let Some(&(from, to)) = out.last().filter(|p| p.1 < h) {
        out.push((from + step, (to + step).min(h)));
    }
    out
}
/// The lines of all pieces, each once. `None` if one of them could not be read.
fn all_lines(e: &OcrEngine, p: &Pixels, pieces: &[(u32, u32)], most: u32) -> Option<Vec<Line>> {
    let row = p.w as usize * 4;
    let mut out: Vec<Line> = vec![];
    for &(from, to) in pieces {
        let part = match to - from == p.h {
            true => fit(p, most),
            false => fit(&Pixels { w: p.w, h: to - from, bgra: p.bgra[from as usize * row..to as usize * row].to_vec() }, most),
        };
        // As it is in the whole picture.
        let k = (to - from) as f32 / part.h as f32;
        let new = lines(e, &part).ok()?.into_iter().map(|l| moved(l, k, from as f32));
        out = joined(out, new.collect(), if from == 0 { f32::MIN } else { from as f32 + SEAM as f32 / 2.0 });
    }
    Some(out)
}
/// The same line in a picture that is `k` times as large, and begins `down` higher.
fn moved(l: Line, k: f32, down: f32) -> Line {
    Line { words: l.words.into_iter().map(|w| Word { at: smooth_core::rect(w.at.x * k, w.at.y * k + down, w.at.w * k, w.at.h * k), ..w }).collect() }
}
/// Two pieces that overlap: up to the middle of that the upper one counts, and then the lower one.
fn joined(mut upper: Vec<Line>, lower: Vec<Line>, seam: f32) -> Vec<Line> {
    // What is right on it may lie a little differently in the two of them.
    const NEAR: f32 = 6.0;
    let middle = |l: &Line| l.at().cy();
    upper.retain(|l| middle(l) < seam);
    let new: Vec<Line> = lower.into_iter().filter(|l| middle(l) >= seam - NEAR && !upper.iter().any(|u| over(u, l))).collect();
    upper.extend(new);
    upper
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
/// Whether two of them are the same place.
fn over(a: &Line, b: &Line) -> bool {
    let part = |a0: f32, a1: f32, b0: f32, b1: f32| (a1.min(b1) - a0.max(b0)) / (a1 - a0).min(b1 - b0).max(1.0);
    let (a, b) = (a.at(), b.at());
    part(a.y, a.bottom(), b.y, b.bottom()) > 0.4 && part(a.x, a.right(), b.x, b.right()) > 0.2
}
/// What the first one has read, with the lines in place that another one knows better.
fn together(read: Vec<(Script, Vec<Line>)>) -> Vec<Line> {
    let mut read = read.into_iter();
    let mut out = read.next().map(|r| r.1).unwrap_or_default();
    let mut mixed = false;
    let mut better: Vec<Line> = vec![];
    for (script, lines) in read {
        better.extend(lines.into_iter().filter(|l| script.has(&l.text())));
    }
    for l in better {
        out.retain(|o| !over(o, &l));
        out.push(l);
        mixed = true;
    }
    if mixed {
        // Otherwise the order stays, which is right for columns too.
        out.sort_by(|a, b| a.at().y.total_cmp(&b.at().y));
    }
    out
}
fn lines(engine: &OcrEngine, p: &Pixels) -> Result<Vec<Line>> {
    let w = DataWriter::new()?;
    w.WriteBytes(&p.bgra)?;
    let b = SoftwareBitmap::CreateCopyFromBuffer(&w.DetachBuffer()?, BitmapPixelFormat::Bgra8, p.w as i32, p.h as i32)?;
    let mut out = vec![];
    let read = engine.RecognizeAsync(&b)?.join()?;
    // It turns what is not level, also by a degree where nothing is wrong, and tells the places as they are after that.
    let angle = read.TextAngle().and_then(|a| a.Value()).unwrap_or(0.0) as f32;
    for l in read.Lines()? {
        let mut words = vec![];
        for w in l.Words()? {
            let r = w.BoundingRect()?;
            words.push(Word { text: w.Text()?.to_string_lossy(), at: turned_back(smooth_core::rect(r.X, r.Y, r.Width, r.Height), angle, (p.w as f32, p.h as f32)) });
        }
        if words.is_empty() {
            continue;
        }
        let line = Line { words };
        let text = line.text();
        out.push(if Script::Arabic.has(&text) || Script::Hebrew.has(&text) { from_the_right(line.words) } else { line });
    }
    Ok(out)
}
/// Where something is in a picture that was turned by some degrees around its middle to have its lines level.
fn turned_back(r: smooth_core::Rect, angle: f32, (w, h): (f32, f32)) -> smooth_core::Rect {
    let (sin, cos) = angle.to_radians().sin_cos();
    let (x, y) = (r.cx() - w / 2.0, r.cy() - h / 2.0);
    r.offset(x * cos - y * sin - x, x * sin + y * cos - y)
}
/// Windows gives the words of a line as they stand from left to right. Arabic and Hebrew begin at the right, and only what is
/// written in other letters, or numbers, goes the other way in between.
fn from_the_right(mut words: Vec<Word>) -> Line {
    words.sort_by(|a, b| b.at.x.total_cmp(&a.at.x));
    let turned = |w: &Word| w.text.chars().any(|c| Script::Arabic.own(c) || Script::Hebrew.own(c));
    Line { words: words.chunk_by(|a, b| turned(a) == turned(b)).flat_map(|part| if turned(&part[0]) { part.to_vec() } else { part.iter().rev().cloned().collect() }).collect() }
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
    fn text(p: &Pixels) -> Option<String> {
        read(p).map(|w| w.text())
    }
    fn com() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
    }
    #[test]
    fn reads_what_is_written_in_a_picture() {
        com();
        let Some(t) = text(&drawn("The boat leaves at 8:30\nfrom the second pier", 13)) else {
            return eprintln!("no language to read here");
        };
        assert_eq!(t, "The boat leaves at 8:30\r\nfrom the second pier");
        let blank = Pixels { w: 60, h: 60, bgra: vec![255; 60 * 60 * 4] };
        assert_eq!(text(&blank).as_deref(), Some(""));
        assert_eq!(text(&Pixels { w: 1, h: 1, bgra: vec![255; 4] }).as_deref(), Some(""), "nothing that small makes it fail");
    }
    /// Where a word is said to be, there is ink, and there is none right beside the line.
    #[test]
    fn every_word_is_where_it_is_said_to_be() {
        com();
        let inked = |p: &Pixels, r: smooth_core::Rect| {
            let dark = |x: u32, y: u32| p.bgra[((y * p.w + x) * 4) as usize] < 128;
            let cells = (r.y.max(0.0) as u32..(r.bottom().ceil() as u32).min(p.h)).flat_map(|y| (r.x.max(0.0) as u32..(r.right().ceil() as u32).min(p.w)).map(move |x| (x, y)));
            cells.filter(|c| dark(c.0, c.1)).count()
        };
        let small = drawn("The boat leaves\nfrom the second pier", 30);
        // Wider than Windows takes: then it is read smaller, but the places are those of the picture.
        let most = OcrEngine::MaxImageDimension().unwrap_or(2600);
        let (w, side) = (most + 900, small.w as usize * 4);
        let mut wide = Pixels { w, h: small.h * 12, bgra: vec![255; (w * small.h * 48) as usize] };
        for y in 0..small.h as usize {
            let at = (y + 300) * w as usize * 4 + 2000;
            wide.bgra[at..at + side].copy_from_slice(&small.bgra[y * side..(y + 1) * side]);
        }
        for p in [small, wide] {
            let Some(r) = read(&p) else { return eprintln!("no language to read here") };
            assert_eq!((r.w, r.h, r.len()), (p.w as f32, p.h as f32, 7), "{}", r.text());
            let all = inked(&p, smooth_core::rect(0.0, 0.0, r.w, r.h));
            let words: Vec<usize> = r.lines.iter().flat_map(|l| &l.words).map(|w| inked(&p, w.at.inset(-1.0, -1.0))).collect();
            assert!(words.iter().all(|n| *n > 40) && words.iter().sum::<usize>() * 100 >= all * 97, "{words:?} of {all}");
        }
    }
    #[test]
    fn a_picture_that_is_not_level_has_its_words_where_they_are() {
        let (r, whole) = (smooth_core::rect(90.0, 40.0, 20.0, 20.0), (200.0, 100.0));
        assert_eq!(turned_back(r, 0.0, whole), r);
        assert_eq!(turned_back(r, 33.0, whole), r, "the middle stays");
        let q = turned_back(smooth_core::rect(140.0, 40.0, 20.0, 20.0), 90.0, whole);
        assert!((q.cx() - 100.0).abs() < 0.01 && (q.cy() - 100.0).abs() < 0.01, "a quarter to the right goes down");
    }
    /// Windows of this computer may not have it, so nothing may fail without.
    #[test]
    fn reads_arabic_beside_english() {
        com();
        if !engines().iter().any(|e| e.0 == Script::Arabic) {
            return eprintln!("no Arabic to read here");
        }
        assert_eq!(text(&drawn("مرحبا بالعالم", 22)).as_deref(), Some("مرحبا بالعالم"));
        let both = text(&drawn("The boat leaves at 8:30\nمرحبا بالعالم", 22)).unwrap();
        assert_eq!(both, "The boat leaves at 8:30\r\nمرحبا بالعالم");
    }
    #[test]
    fn the_one_who_knows_the_letters_is_believed() {
        let line = |text: &str, y: f32| Line { words: vec![Word { text: text.into(), at: smooth_core::rect(10.0, y, 200.0, 20.0) }] };
        let together = |read| super::together(read).iter().map(Line::text).collect::<Vec<_>>();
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
        let at = |w: &[&str]| from_the_right(w.iter().enumerate().map(|(i, w)| Word { text: w.to_string(), at: smooth_core::rect(i as f32, 0.0, 1.0, 1.0) }).collect()).text();
        assert_eq!(at(&["بالعالم", "مرحبا"]), "مرحبا بالعالم");
        assert_eq!(at(&["الآن", "Visual", "Studio", "افتح"]), "افتح Visual Studio الآن");
        assert_eq!(at(&[]), "");
    }
    /// The letters alone, in one colour, with nothing behind them.
    fn letters_only(text: &str, light: bool) -> Pixels {
        let mut p = drawn(text, 13);
        for c in p.bgra.as_chunks_mut::<4>().0 {
            let ink = 255 - c[1];
            *c = [if light { ink } else { 0 }; 4];
            c[3] = ink;
        }
        p
    }
    #[test]
    fn letters_with_nothing_behind_them_are_read() {
        com();
        for light in [false, true] {
            let Some(t) = text(&letters_only("The boat leaves at 8:30", light)) else {
                return eprintln!("no language to read here");
            };
            assert_eq!(t, "The boat leaves at 8:30", "light: {light}");
        }
        let solid = Pixels { w: 1, h: 1, bgra: vec![9, 9, 9, 255] };
        assert!(matches!(on_paper(&solid), Cow::Borrowed(_)));
        let dark = Pixels { w: 2, h: 1, bgra: vec![0, 0, 0, 255, 0, 0, 0, 0] };
        assert_eq!(on_paper(&dark).bgra, [0, 0, 0, 255, 255, 255, 255, 255]);
        let half = Pixels { w: 1, h: 1, bgra: vec![100, 100, 100, 100] };
        assert_eq!(on_paper(&half).bgra, [100, 100, 100, 255], "light ones are laid on black");
    }
    #[test]
    fn a_long_picture_is_read_in_pieces() {
        com();
        assert_eq!(pieces(900, 1000), [(0, 900)]);
        assert_eq!(pieces(2000, 1000), [(0, 1000), (760, 1760), (1520, 2000)]);
        assert_eq!(pieces(0, 1000), [(0, 0)]);
        let Some((_, e)) = engines().into_iter().find(|e| e.0 == Script::Latin) else {
            return eprintln!("no language to read here");
        };
        let mut long = Pixels { w: 700, h: 0, bgra: vec![] };
        let written: Vec<String> = (200..).map(|n: u32| n.to_string()).filter(|n| !n.contains('1')).take(36).map(|n| format!("The boat number {n} leaves the pier")).collect();
        for w in written.chunks(3) {
            let part = drawn(&w.join("\n"), 13);
            long.h += part.h;
            long.bgra.extend(part.bgra);
        }
        // Whatever the seams go through, every line is there once and in its place.
        for tall in [471, 533] {
            let read = all_lines(&e, &long, &pieces(long.h, tall), 10_000).unwrap();
            // It sees a speck before some of the numbers.
            assert_eq!(read.iter().map(|l| l.text().replace('\'', "")).collect::<Vec<_>>(), written, "{tall}");
            assert!(read.windows(2).all(|l| l[0].at().y < l[1].at().y));
        }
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
}
