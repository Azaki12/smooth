//! Pictures in and out of memory: icons, files, bitmaps.
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Premultiplied BGRA.
#[derive(Clone, PartialEq)]
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}
impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}x{}", self.w, self.h)
    }
}

impl Pixels {
    pub fn rgba(&self) -> Vec<u8> {
        self.bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect()
    }
    /// Shrink by averaging; used for colour extraction and blurring.
    pub fn shrink(&self, w: u32, h: u32) -> Pixels {
        let (w, h) = (w.clamp(1, self.w.max(1)), h.clamp(1, self.h.max(1)));
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let (y0, y1) = (y * self.h / h, ((y + 1) * self.h / h).max(y * self.h / h + 1));
            for x in 0..w {
                let (x0, x1) = (x * self.w / w, ((x + 1) * self.w / w).max(x * self.w / w + 1));
                let mut s = [0u32; 4];
                for yy in y0..y1 {
                    for p in self.bgra[((yy * self.w + x0) * 4) as usize..((yy * self.w + x1) * 4) as usize].as_chunks::<4>().0 {
                        for i in 0..4 {
                            s[i] += p[i] as u32;
                        }
                    }
                }
                let n = (y1 - y0) * (x1 - x0);
                out.extend(s.map(|v| (v / n) as u8));
            }
        }
        Pixels { w, h, bgra: out }
    }
    /// Three box passes: close to a Gaussian and fast.
    pub fn blur(&mut self, radius: usize) {
        let (w, h) = (self.w as usize, self.h as usize);
        if w == 0 || h == 0 || radius == 0 {
            return;
        }
        let mut tmp = vec![0u8; self.bgra.len()];
        let pass = |src: &[u8], dst: &mut [u8], n: usize, lines: usize, step: usize, line: usize| {
            for l in 0..lines {
                let at = |i: isize| l * line + (i.clamp(0, n as isize - 1) as usize) * step;
                for c in 0..4 {
                    let r = radius as isize;
                    let mut sum: u32 = (-r..=r).map(|i| src[at(i) + c] as u32).sum();
                    for i in 0..n as isize {
                        dst[at(i) + c] = (sum / (2 * r as u32 + 1)) as u8;
                        sum = sum + src[at(i + r + 1) + c] as u32 - src[at(i - r) + c] as u32;
                    }
                }
            }
        };
        for _ in 0..3 {
            pass(&self.bgra, &mut tmp, w, h, 4, w * 4);
            pass(&tmp, &mut self.bgra, h, w, w * 4, 4);
        }
    }
}

pub(crate) fn wic() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}
/// The largest photos of telephones have 200 million points.
fn allowed(w: u32, h: u32) -> bool {
    w <= 20_000 && h <= 20_000 && w as u64 * h as u64 <= 210_000_000
}
/// So that its longer side is at most `max` (0: as it is).
fn within(max: u32) -> impl Fn(u32, u32) -> Option<(u32, u32)> {
    move |w, h| {
        let k = max as f64 / w.max(h).max(1) as f64;
        allowed(w, h).then_some(if max > 0 && k < 1.0 { times(w, h, k) } else { (w, h) })
    }
}
fn times(w: u32, h: u32, k: f64) -> (u32, u32) {
    (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1))
}
/// Letters have to keep their size, so a long picture stays as long as it is. Only the largest photos are made smaller.
fn to_read(w: u32, h: u32) -> Option<(u32, u32)> {
    const MOST: u64 = 80_000_000;
    let points = w as u64 * h as u64;
    (w <= 100_000 && h <= 100_000 && points <= 210_000_000).then(|| if points > MOST { times(w, h, (MOST as f64 / points as f64).sqrt()) } else { (w, h) })
}
/// Cameras write down how they were held instead of turning the picture: the sign for that in a photo, 1 being upright.
fn held(f: &IWICBitmapDecoder, frame: &IWICBitmapFrameDecode) -> u16 {
    let read = || unsafe {
        let place = match f.GetContainerFormat()? {
            k if k == GUID_ContainerFormatJpeg => w!("/app1/ifd/{ushort=274}"),
            k if k == GUID_ContainerFormatTiff => w!("/ifd/{ushort=274}"),
            _ => return Ok(1),
        };
        let mut v = StructuredStorage::PROPVARIANT::default();
        frame.GetMetadataQueryReader()?.GetMetadataByName(place, &mut v)?;
        u16::try_from(&v)
    };
    read().unwrap_or(1)
}
/// Upright, whichever way it was held.
fn upright(p: Pixels, held: u16) -> Pixels {
    let (w, h) = (p.w as usize, p.h as usize);
    // Where a point comes from: along the lines, or down the columns, from either end.
    let (turned, back, up) = match held {
        2 => (false, true, false),
        3 => (false, true, true),
        4 => (false, false, true),
        5 => (true, false, false),
        6 => (true, true, false),
        7 => (true, true, true),
        8 => (true, false, true),
        _ => return p,
    };
    let (nw, nh) = if turned { (h, w) } else { (w, h) };
    let src = p.bgra.as_chunks::<4>().0;
    let mut bgra = Vec::with_capacity(p.bgra.len());
    for y in 0..nh {
        for x in 0..nw {
            let (x, y) = (if back { nw - 1 - x } else { x }, if up { nh - 1 - y } else { y });
            bgra.extend(src[if turned { x * w + y } else { y * w + x }]);
        }
    }
    Pixels { w: nw as u32, h: nh as u32, bgra }
}
/// `size`: how large it is to be, or `None` if it is too large for that.
fn copy_out(f: &IWICImagingFactory, src: &IWICBitmapSource, size: impl Fn(u32, u32) -> Option<(u32, u32)>) -> Result<Pixels> {
    unsafe {
        let (mut w, mut h) = (0, 0);
        src.GetSize(&mut w, &mut h)?;
        let to = size(w, h).filter(|_| w > 0 && h > 0).ok_or(Error::from(E_FAIL))?;
        let mut src = src.clone();
        if to != (w, h) {
            (w, h) = to;
            let s = f.CreateBitmapScaler()?;
            s.Initialize(&src, w, h, WICBitmapInterpolationModeFant)?;
            src = s.cast()?;
        }
        let c = f.CreateFormatConverter()?;
        c.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut bgra = vec![0u8; w as usize * h as usize * 4];
        c.CopyPixels(std::ptr::null(), w * 4, &mut bgra)?;
        Ok(Pixels { w, h, bgra })
    }
}
/// Decode a picture file, scaled down so that its longer side is at most `max` (0: as it is).
pub fn load(path: &str, max: u32) -> Result<Pixels> {
    load_as(path, within(max))
}
/// The same for somebody who reads what is written in it.
pub fn load_to_read(path: &str) -> Result<Pixels> {
    load_as(path, to_read)
}
fn load_as(path: &str, size: impl Fn(u32, u32) -> Option<(u32, u32)>) -> Result<Pixels> {
    unsafe {
        let f = wic()?;
        let d = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        // Icon files hold several sizes; take the biggest.
        let mut best: Option<(u32, IWICBitmapFrameDecode)> = None;
        for i in 0..d.GetFrameCount()?.min(16) {
            let fr = d.GetFrame(i)?;
            let (mut w, mut h) = (0, 0);
            fr.GetSize(&mut w, &mut h)?;
            if best.as_ref().is_none_or(|b| w > b.0) {
                best = Some((w, fr));
            }
        }
        let (_, fr) = best.ok_or(Error::from(E_FAIL))?;
        Ok(upright(copy_out(&f, &fr.cast()?, size)?, held(&d, &fr)))
    }
}
pub fn decode(bytes: &[u8], max: u32) -> Result<Pixels> {
    decode_as(bytes, within(max))
}
/// The same for somebody who reads what is written in it.
pub fn decode_to_read(bytes: &[u8]) -> Result<Pixels> {
    decode_as(bytes, to_read)
}
fn decode_as(bytes: &[u8], size: impl Fn(u32, u32) -> Option<(u32, u32)>) -> Result<Pixels> {
    unsafe {
        let f = wic()?;
        let s = f.CreateStream()?;
        s.InitializeFromMemory(bytes)?;
        let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let fr = d.GetFrame(0)?;
        Ok(upright(copy_out(&f, &fr.cast()?, size)?, held(&d, &fr)))
    }
}
/// How many points a picture has, without reading them.
pub fn points(bytes: &[u8]) -> Option<u64> {
    unsafe {
        let f = wic().ok()?;
        let s = f.CreateStream().ok()?;
        s.InitializeFromMemory(bytes).ok()?;
        let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        let (mut w, mut h) = (0, 0);
        d.GetFrame(0).ok()?.GetSize(&mut w, &mut h).ok()?;
        Some(w as u64 * h as u64)
    }
}
/// As a PNG file.
pub fn png(p: &Pixels) -> Result<Vec<u8>> {
    encoded(p, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA)
}
/// As a JPEG file, which is much smaller for a photo. Nothing in it can be seen through.
pub fn jpeg(p: &Pixels) -> Result<Vec<u8>> {
    encoded(p, GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR)
}
pub fn is_png(b: &[u8]) -> bool {
    b.starts_with(b"\x89PNG")
}
pub fn is_jpeg(b: &[u8]) -> bool {
    b.starts_with(&[0xff, 0xd8, 0xff])
}
fn encoded(p: &Pixels, kind: GUID, mut fmt: GUID) -> Result<Vec<u8>> {
    unsafe {
        let f = wic()?;
        let bmp = f.CreateBitmapFromMemory(p.w, p.h, &GUID_WICPixelFormat32bppPBGRA, p.w * 4, &p.bgra)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&bmp, &fmt, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let s = StructuredStorage::CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
        let e = f.CreateEncoder(&kind, std::ptr::null())?;
        e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let mut fr = None;
        e.CreateNewFrame(&mut fr, std::ptr::null_mut())?;
        let fr = fr.ok_or(Error::from(E_FAIL))?;
        fr.Initialize(None)?;
        fr.SetSize(p.w, p.h)?;
        fr.SetPixelFormat(&mut fmt)?;
        fr.WriteSource(&c, std::ptr::null())?;
        fr.Commit()?;
        e.Commit()?;
        let mut size = 0;
        s.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
        s.Seek(0, STREAM_SEEK_SET, None)?;
        let (mut out, mut n) = (vec![0u8; size as usize], 0);
        s.Read(out.as_mut_ptr() as _, size as u32, Some(&mut n)).ok()?;
        out.truncate(n as usize);
        Ok(out)
    }
}
pub fn save_png(path: &std::path::Path, p: &Pixels) -> Result<()> {
    Ok(std::fs::write(path, png(p)?)?)
}

/// Pixels of a GDI bitmap. Frees nothing.
pub fn from_hbitmap(b: HBITMAP) -> Option<Pixels> {
    unsafe {
        let mut m = BITMAP::default();
        if GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as _)) == 0 || m.bmWidth <= 0 || m.bmHeight == 0 {
            return None;
        }
        let (w, h) = (m.bmWidth, m.bmHeight.abs());
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bgra = vec![0u8; w as usize * h as usize * 4];
        let dc = GetDC(None);
        let n = GetDIBits(dc, b, 0, h as u32, Some(bgra.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        (n != 0).then_some(Pixels { w: w as u32, h: h as u32, bgra })
    }
}
fn premultiply(p: &mut Pixels) {
    for q in p.bgra.as_chunks_mut::<4>().0 {
        let a = q[3] as u32;
        for c in &mut q[..3] {
            *c = (*c as u32 * a / 255) as u8;
        }
    }
}
pub fn from_hicon(icon: HICON) -> Option<Pixels> {
    unsafe {
        let mut i = ICONINFO::default();
        GetIconInfo(icon, &mut i).ok()?;
        let color = (!i.hbmColor.is_invalid()).then(|| from_hbitmap(i.hbmColor)).flatten();
        let mask = from_hbitmap(i.hbmMask);
        let _ = DeleteObject(i.hbmColor.into());
        let _ = DeleteObject(i.hbmMask.into());
        let mut p = color?;
        if p.bgra.as_chunks::<4>().0.iter().all(|q| q[3] == 0) {
            // An old icon without alpha: the mask says what is transparent.
            let m = mask?;
            for (q, m) in p.bgra.as_chunks_mut::<4>().0.iter_mut().zip(m.bgra.as_chunks::<4>().0) {
                q[3] = if m[0] == 0 { 255 } else { 0 };
            }
        }
        premultiply(&mut p);
        Some(p)
    }
}
/// Trim transparent margins, so icons from different sources end up the same size.
pub fn trim(p: Pixels) -> Pixels {
    let (w, h) = (p.w as usize, p.h as usize);
    let on = |x: usize, y: usize| p.bgra[(y * w + x) * 4 + 3] > 12;
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if on(x, y) {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    if x1 <= x0 {
        return p;
    }
    // Keep it square and centred.
    let s = (x1 - x0).max(y1 - y0);
    if s * 100 >= w.max(h) * 92 {
        return p;
    }
    let (cx, cy) = (x0 + x1, y0 + y1);
    let mut out = vec![0u8; s * s * 4];
    for y in 0..s {
        for x in 0..s {
            let (sx, sy) = ((cx + 2 * x) as isize - s as isize, (cy + 2 * y) as isize - s as isize);
            let (sx, sy) = (sx / 2, sy / 2);
            if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                let i = (sy as usize * w + sx as usize) * 4;
                out[(y * s + x) * 4..][..4].copy_from_slice(&p.bgra[i..i + 4]);
            }
        }
    }
    Pixels { w: s as u32, h: s as u32, bgra: out }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_photo_is_upright_however_the_camera_was_held() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        // Dark, but red in the first corner and green in the one to the right of it.
        let (w, h) = (96usize, 64usize);
        let point = |i: usize| match (i % w < 32, i % w >= 64, i / w < 32) {
            (true, _, true) => [0, 0, 255, 255],
            (_, true, true) => [0, 255, 0, 255],
            _ => [0, 0, 0, 255],
        };
        let plain = jpeg(&Pixels { w: w as u32, h: h as u32, bgra: (0..w * h).flat_map(point).collect() }).unwrap();
        assert!(is_jpeg(&plain) && !is_png(&plain));
        let corners = |p: &Pixels| {
            let (w, h) = (p.w as usize, p.h as usize);
            [(8, 8), (w - 8, 8), (8, h - 8), (w - 8, h - 8)].map(|(x, y)| {
                let q = p.bgra.as_chunks::<4>().0[y * w + x];
                if q[2] > 128 {
                    'r'
                } else if q[1] > 128 {
                    'g'
                } else {
                    '-'
                }
            })
        };
        let want = ["rg--", "gr--", "--gr", "--rg", "r-g-", "-r-g", "-g-r", "g-r-"];
        for (n, want) in (1u8..).zip(want) {
            let mut b = plain[..2].to_vec();
            b.extend(b"\xff\xe1\x00\x22Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0");
            b.extend([n, 0, 0, 0, 0, 0, 0]);
            b.extend(&plain[2..]);
            for max in [0, 48] {
                let p = decode(&b, max).unwrap();
                assert_eq!((p.w > p.h, corners(&p).iter().collect::<String>()), (n < 5, want.to_string()), "{n} {max}");
            }
        }
        assert_eq!(corners(&decode(&plain, 0).unwrap()), ['r', 'g', '-', '-']);
    }
    #[test]
    fn a_long_picture_keeps_its_letters() {
        assert_eq!((to_read(1100, 19_500), to_read(1100, 45_000)), (Some((1100, 19_500)), Some((1100, 45_000))));
        let (w, h) = to_read(16_000, 12_000).unwrap();
        assert!(w as u64 * h as u64 <= 80_000_000 && (w, h) > (10_000, 7_500), "a photo gets smaller: {w} {h}");
        assert_eq!((to_read(60_000, 60_000), to_read(200_000, 10)), (None, None));
        assert_eq!((within(100)(400, 200), within(100)(40, 20), within(0)(400, 200), within(0)(1, 20_001)), (Some((100, 50)), Some((40, 20)), Some((400, 200)), None));
    }
    #[test]
    fn trimming_keeps_the_drawing() {
        let mut p = Pixels { w: 32, h: 32, bgra: vec![0; 32 * 32 * 4] };
        for y in 12..20 {
            for x in 8..24 {
                p.bgra[(y * 32 + x) * 4 + 3] = 255;
            }
        }
        let t = trim(p);
        assert_eq!((t.w, t.h), (16, 16));
        assert_eq!(t.bgra.as_chunks::<4>().0.iter().filter(|q| q[3] == 255).count(), 8 * 16);
    }
    #[test]
    fn blur_keeps_brightness() {
        let mut p = Pixels { w: 40, h: 20, bgra: vec![100; 40 * 20 * 4] };
        p.blur(6);
        assert!(p.bgra.iter().all(|v| *v == 100));
        assert_eq!(p.shrink(4, 4).bgra, vec![100; 64]);
    }
    /// A tiny file can say that it is as large as a town.
    #[test]
    fn a_picture_nobody_could_hold_is_refused() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let png = |w: u32, h: u32| {
            let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
            let mut chunk = |kind: &[u8], data: &[u8]| {
                let body = [kind, data].concat();
                let crc = !body.iter().fold(!0u32, |c, b| (0..8).fold(c ^ *b as u32, |c, _| if c & 1 == 1 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }));
                out.extend((data.len() as u32).to_be_bytes());
                out.extend(body);
                out.extend(crc.to_be_bytes());
            };
            chunk(b"IHDR", &[&w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 6, 0, 0, 0]].concat());
            chunk(b"IDAT", &[0x78, 1, 1, 0, 0, 0xff, 0xff, 0, 0, 0, 1]);
            chunk(b"IEND", b"");
            out
        };
        for (w, h) in [(200_000, 200_000), (30_000, 10), (19_000, 19_000)] {
            assert!(decode(&png(w, h), 0).is_err() && decode(&png(w, h), 256).is_err(), "{w} x {h}");
        }
        assert!(allowed(1, 1) && allowed(16_320, 12_240) && !allowed(20_001, 1) && !allowed(20_000, 20_000));
    }
}
