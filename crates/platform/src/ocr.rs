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
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().or_else(|_| {
        let all = OcrEngine::AvailableRecognizerLanguages()?;
        OcrEngine::TryCreateFromLanguage(&all.GetAt(0)?)
    });
    let engine = engine.ok()?;
    let most = OcrEngine::MaxImageDimension().unwrap_or(2600);
    Some(words(&engine, &fit(p, most)).unwrap_or_default())
}
fn words(engine: &OcrEngine, p: &Pixels) -> Result<String> {
    let w = DataWriter::new()?;
    w.WriteBytes(&p.bgra)?;
    let b = SoftwareBitmap::CreateCopyFromBuffer(&w.DetachBuffer()?, BitmapPixelFormat::Bgra8, p.w as i32, p.h as i32)?;
    let mut out = vec![];
    for l in engine.RecognizeAsync(&b)?.join()?.Lines()? {
        out.push(close_up(&l.Text()?.to_string_lossy()));
    }
    Ok(out.join("\r\n"))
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
