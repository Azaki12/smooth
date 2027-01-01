//! Reading and writing the clipboard. Anything a password manager marks as secret is ignored.
use crate::image::Pixels;
use smooth_core::markup::{from_clip, to_clip};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Clip {
    Text(String),
    /// The same with its looks, as HTML. They are empty if there are too many of them, and so is the text if it is a picture alone.
    Styled(String, String),
    /// A text longer than anybody keeps.
    Long,
    Files(Vec<String>),
    Image(Pixels),
    /// A picture as a PNG file has it, with whatever is transparent in it.
    Png(Vec<u8>),
}

struct Open;
impl Open {
    fn new(owner: isize) -> Option<Open> {
        // Another program may be holding it for a moment.
        for _ in 0..8 {
            if unsafe { OpenClipboard(Some(crate::util::hwnd(owner))) }.is_ok() {
                return Some(Open);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        None
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// The window that last put something in.
pub fn owner() -> isize {
    unsafe { GetClipboardOwner() }.map_or(0, crate::util::id)
}
/// The program that window belongs to, if it can be told.
pub fn owner_program() -> Option<String> {
    let h = unsafe { GetClipboardOwner() }.ok()?;
    crate::util::process_path(crate::wins::pid(h))
}
/// A number that grows with every change of the clipboard. Zero is unknown.
pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}
/// Ask to be told, through `WM_CLIPBOARDUPDATE`, when the clipboard changes.
pub fn watch(h: isize) {
    unsafe {
        let _ = AddClipboardFormatListener(crate::util::hwnd(h));
    }
}

/// More than this is not something to keep a note of.
const LONGEST: usize = 1_000_000;
/// Nor are looks that take so much.
const STYLED: usize = 40 << 20;
/// The name under which programs leave a text with its looks.
const HTML: PCWSTR = w!("HTML Format");
/// Nor are more files than this. A part of them would look like all, and long lists take Windows ever longer.
const MOST_FILES: u32 = 2_000;
/// The name under which programs leave a picture as a PNG file.
const PNG: PCWSTR = w!("PNG");

/// Text in a block of memory that another program filled, with or without a zero at its end.
/// # Safety
/// `g` must be a live handle.
pub unsafe fn text_in(g: HGLOBAL) -> Option<String> {
    unsafe { any_text(g) }.filter(|t| !t.trim().is_empty() && t.len() < LONGEST)
}
unsafe fn any_text(g: HGLOBAL) -> Option<String> {
    let b = unsafe { copy(g) }?;
    Some(crate::util::text(&b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()))
}
fn bytes(format: u32) -> Option<Vec<u8>> {
    unsafe { copy(HGLOBAL(GetClipboardData(format).ok()?.0)) }
}
unsafe fn copy(g: HGLOBAL) -> Option<Vec<u8>> {
    unsafe {
        let p = GlobalLock(g) as *const u8;
        if p.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts(p, GlobalSize(g)).to_vec();
        let _ = GlobalUnlock(g);
        Some(v)
    }
}

pub fn read(owner: isize) -> Option<Clip> {
    read_changed(owner, &mut 0)
}

/// Several notifications may refer to the same clipboard contents. Check while
/// open, before copying or decoding a potentially large bitmap. Zero is unknown.
pub fn read_changed(owner: isize, last: &mut u32) -> Option<Clip> {
    unsafe {
        let _open = Open::new(owner)?;
        let sequence = GetClipboardSequenceNumber();
        if sequence != 0 && sequence == *last {
            return None;
        }
        let clip = read_open()?;
        *last = GetClipboardSequenceNumber();
        Some(clip)
    }
}

fn read_open() -> Option<Clip> {
    unsafe {
        let has = |f: u32| IsClipboardFormatAvailable(f).is_ok();
        for name in [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("Clipboard Viewer Ignore")] {
            if has(RegisterClipboardFormatW(name)) {
                return None;
            }
        }
        let history = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        if has(history) && bytes(history).is_some_and(|b| b.first() == Some(&0)) {
            return None;
        }
        if has(CF_HDROP.0 as u32) {
            let d = HDROP(GetClipboardData(CF_HDROP.0 as u32).ok()?.0);
            return Some(Clip::Files(dropped(d))).filter(|c| *c != Clip::Files(vec![]));
        }
        let (html, png) = (RegisterClipboardFormatW(HTML), RegisterClipboardFormatW(PNG));
        let text = has(CF_UNICODETEXT.0 as u32).then(|| any_text(HGLOBAL(GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?.0))).flatten();
        let blank = text.as_ref().is_none_or(|t| t.chars().all(|c| matches!(c, ' ' | '\u{a0}')));
        // A picture that comes with a space, or with a page around it, is a picture. Empty cells, which end in a line break, are none.
        if text.is_some() && !(blank && (has(png) || has(CF_DIB.0 as u32))) || text.is_none() && has(html) && !has(png) && !has(CF_DIB.0 as u32) {
            let text = text.unwrap_or_default();
            if text.len() >= LONGEST {
                return Some(Clip::Long);
            }
            let Some(page) = has(html).then(|| bytes(html)).flatten() else { return Some(Clip::Text(text)) };
            let page = if page.len() < STYLED { from_clip(&page) } else { Some(String::new()) };
            return Some(match page {
                Some(page) => Clip::Styled(text, page),
                None => Clip::Text(text),
            });
        }
        // The usual bitmap knows nothing of transparency.
        if let Some(b) = has(png).then(|| bytes(png)).flatten().filter(|b| b.starts_with(b"\x89PNG\r\n\x1a\n")) {
            return Some(Clip::Png(b));
        }
        if has(CF_DIB.0 as u32) {
            return dib(&bytes(CF_DIB.0 as u32)?).map(Clip::Image);
        }
        None
    }
}

/// Paths carried by a drag or a file copy; none if there are too many.
pub fn dropped(d: HDROP) -> Vec<String> {
    unsafe {
        let n = DragQueryFileW(d, u32::MAX, None);
        if n > MOST_FILES {
            return vec![];
        }
        (0..n)
            .map(|i| {
                let mut b = vec![0u16; DragQueryFileW(d, i, None) as usize + 1];
                DragQueryFileW(d, i, Some(&mut b));
                crate::util::text(&b)
            })
            .collect()
    }
}

/// A device-independent bitmap. GDI converts every variant for us.
fn dib(b: &[u8]) -> Option<Pixels> {
    unsafe {
        if b.len() < size_of::<BITMAPINFOHEADER>() {
            return None;
        }
        let h = std::ptr::read_unaligned(b.as_ptr() as *const BITMAPINFOHEADER);
        let (w, rows) = (h.biWidth, h.biHeight.unsigned_abs());
        if h.biSize < 40 || w <= 0 || rows == 0 || w > 20_000 || rows > 20_000 || !matches!(h.biBitCount, 8 | 16 | 24 | 32) {
            return None;
        }
        let colors = if h.biBitCount <= 8 {
            if h.biClrUsed > 0 {
                h.biClrUsed.min(256)
            } else {
                1 << h.biBitCount
            }
        } else {
            h.biClrUsed.min(256)
        };
        let masks = if h.biCompression == BI_BITFIELDS.0 && h.biSize == 40 { 12 } else { 0 };
        let start = h.biSize as usize + masks + colors as usize * 4;
        let stride = (w as usize * h.biBitCount as usize).div_ceil(32) * 4;
        if b.len() < start + stride * rows as usize {
            return None;
        }
        let dc = GetDC(None);
        let bmp = CreateDIBitmap(dc, Some(&h), CBM_INIT as u32, Some(b.as_ptr().add(start) as _), Some(b.as_ptr() as *const BITMAPINFO), DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let mut p = crate::image::from_hbitmap(bmp)?;
        let _ = DeleteObject(bmp.into());
        p.bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|q| q[3] = 255);
        Some(p)
    }
}

/// The picture on white paper, from the bottom row up.
fn as_dib(p: &Pixels) -> Vec<u8> {
    let h = BITMAPINFOHEADER { biSize: 40, biWidth: p.w as i32, biHeight: p.h as i32, biPlanes: 1, biBitCount: 32, ..Default::default() };
    let mut b = Vec::with_capacity(40 + p.bgra.len());
    b.extend_from_slice(unsafe { std::slice::from_raw_parts(&h as *const _ as *const u8, 40) });
    for row in p.bgra.chunks_exact(p.w as usize * 4).rev() {
        b.extend(row.as_chunks::<4>().0.iter().flat_map(|q| {
            let rest = 255 - q[3];
            [q[0].saturating_add(rest), q[1].saturating_add(rest), q[2].saturating_add(rest), 255]
        }));
    }
    b
}
fn put(format: u32, data: &[u8]) -> bool {
    unsafe {
        let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, data.len()) else { return false };
        let p = GlobalLock(g) as *mut u8;
        if p.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        let _ = GlobalUnlock(g);
        SetClipboardData(format, Some(HANDLE(g.0))).is_ok()
    }
}
/// What tells Windows and others that keep lists to leave something alone, as password managers do it.
fn hush() -> bool {
    [(w!("ExcludeClipboardContentFromMonitorProcessing"), 1u32), (w!("CanIncludeInClipboardHistory"), 0), (w!("CanUploadToCloudClipboard"), 0)]
        .into_iter()
        .all(|(name, v)| put(unsafe { RegisterClipboardFormatW(name) }, &v.to_le_bytes()))
}
/// A text that nobody is to keep.
pub fn write_secret(owner: isize, t: &str) -> bool {
    let Some(_open) = Open::new(owner) else { return false };
    unsafe {
        let _ = EmptyClipboard();
    }
    // First the warning: without it there is no text either.
    hush() && put_text(t)
}
fn put_text(t: &str) -> bool {
    put(CF_UNICODETEXT.0 as u32, &t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<_>>())
}
pub fn write(owner: isize, c: &Clip) -> bool {
    unsafe {
        let Some(_open) = Open::new(owner) else { return false };
        let _ = EmptyClipboard();
        match c {
            Clip::Text(t) => put_text(t),
            // Whoever takes only letters gets those.
            Clip::Styled(t, html) => (t.is_empty() || put_text(t)) && put(RegisterClipboardFormatW(HTML), &to_clip(html)),
            Clip::Long => false,
            Clip::Files(f) => {
                // DROPFILES: offset 20, unicode names, a double zero at the end.
                let mut b = vec![0u8; 20];
                b[0] = 20;
                b[16] = 1;
                b.extend(f.iter().flat_map(|f| f.encode_utf16().chain([0])).chain([0]).flat_map(u16::to_le_bytes));
                put(CF_HDROP.0 as u32, &b)
            }
            Clip::Image(p) => put(CF_DIB.0 as u32, &as_dib(p)),
            // Both, because half of all programs know only one of them.
            Clip::Png(b) => {
                let plain = crate::image::decode(b, 0).is_ok_and(|p| put(CF_DIB.0 as u32, &as_dib(&p)));
                put(RegisterClipboardFormatW(PNG), b) || plain
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transparent_pictures_lie_on_white() {
        // Clear, half red (premultiplied), solid blue, above a row of black.
        let top = [[0, 0, 0, 0], [0, 0, 128, 128], [255, 0, 0, 255]];
        let p = Pixels { w: 3, h: 2, bgra: top.into_iter().chain([[0, 0, 0, 255]; 3]).flatten().collect() };
        let back = dib(&as_dib(&p)).unwrap();
        let want = [[255, 255, 255, 255], [127, 127, 255, 255], [255, 0, 0, 255]];
        assert_eq!((back.w, back.h), (3, 2));
        assert_eq!(back.bgra, want.into_iter().chain([[0, 0, 0, 255]; 3]).flatten().collect::<Vec<u8>>());
    }
    /// Has a clipboard of its own, so nothing of the user is touched. The whole process moves there, so it runs alone.
    #[test]
    #[ignore = "moves the process to another window station"]
    fn a_secret_is_for_nobody_to_keep() {
        use windows::Win32::System::StationsAndDesktops::*;
        use windows::Win32::UI::WindowsAndMessaging::*;
        std::thread::spawn(|| unsafe {
            let there = CreateWindowStationW(None, 0, 0x37f, None).unwrap();
            SetProcessWindowStation(there).unwrap();
            let desk = CreateDesktopW(w!("d"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            let h = CreateWindowExW(Default::default(), w!("STATIC"), None, Default::default(), 0, 0, 0, 0, None, None, None, None).unwrap();
            let me = crate::util::id(h);
            assert!(write(me, &Clip::Text("open".into())));
            assert_eq!(read(me), Some(Clip::Text("open".into())));
            let styled = Clip::Styled("zażółć".into(), "<b>zażółć</b> 😀".into());
            assert!(write(me, &styled));
            let Some(Clip::Styled(t, page)) = read(me) else { panic!("it has looks") };
            assert!(t == "zażółć" && page.contains("<!--StartFragment--><b>zażółć</b> 😀<!--EndFragment-->"));
            // A picture alone, a space, and what is too much.
            assert!(write(me, &Clip::Styled(String::new(), "<img src=\"data:\">".into())));
            assert!(matches!(read(me), Some(Clip::Styled(t, page)) if t.is_empty() && page.contains("<img")));
            assert!(write(me, &Clip::Text(" ".into())));
            assert_eq!(read(me), Some(Clip::Text(" ".into())));
            assert!(write(me, &Clip::Text("x".repeat(LONGEST))));
            assert_eq!(read(me), Some(Clip::Long));
            assert!(write(me, &Clip::Styled("x".into(), "y".repeat(STYLED))));
            assert_eq!(read(me), Some(Clip::Styled("x".into(), String::new())));
            assert!(write_secret(me, "482913"));
            assert_eq!(read(me), None, "not even this program");
            let _open = Open::new(me).unwrap();
            assert_eq!(text_in(HGLOBAL(GetClipboardData(CF_UNICODETEXT.0 as u32).unwrap().0)).as_deref(), Some("482913"), "but it can be pasted");
            for name in [w!("CanIncludeInClipboardHistory"), w!("CanUploadToCloudClipboard")] {
                assert_eq!(bytes(RegisterClipboardFormatW(name)).unwrap()[..4], [0; 4]);
            }
        })
        .join()
        .unwrap();
    }
    #[test]
    fn many_files_are_kept_whole_or_not_at_all() {
        let kept = |n: u32| {
            let paths: Vec<String> = (0..n).map(|i| format!(r"C:\Trip\{i}.jpg")).collect();
            // DROPFILES, as in `write`.
            let mut b = vec![0u8; 20];
            b[0] = 20;
            b[16] = 1;
            b.extend(paths.iter().flat_map(|p| p.encode_utf16().chain([0])).chain([0]).flat_map(u16::to_le_bytes));
            unsafe {
                let g = GlobalAlloc(GMEM_FIXED, b.len()).unwrap();
                std::ptr::copy_nonoverlapping(b.as_ptr(), g.0 as *mut u8, b.len());
                let v = dropped(HDROP(g.0));
                let _ = GlobalFree(Some(g));
                (v == paths, v.len())
            }
        };
        assert_eq!(kept(800), (true, 800));
        assert_eq!(kept(MOST_FILES), (true, 2000));
        assert_eq!(kept(MOST_FILES + 1), (false, 0));
    }
}
