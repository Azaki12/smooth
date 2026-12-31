//! Pictures that were copied. They are kept encrypted like everything else, under the sum of their points. Other programs can
//! only take files, so they are lent one for a while.
use crate::kept::NOTE_PICTURES;
use crate::win::Role;
use smooth_core::stash::{own_picture, Picture, StashItem};
use smooth_platform::image::Pixels;
use smooth_platform::vault::Vault;
use smooth_platform::{image, util, vault};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub const FOLDER: &str = "pictures";
pub fn label(id: &str) -> String {
    label_in(FOLDER, id)
}
fn label_in(folder: &str, id: &str) -> String {
    format!("{folder}/{id}")
}
/// One on a note.
pub fn on_note(id: &str) -> Option<Vec<u8>> {
    vault::own().read(&label_in(NOTE_PICTURES, id)).ok().flatten()
}
/// One of ours, or a file of the user.
pub fn read(id: &str) -> Option<Vec<u8>> {
    if own_picture(id) {
        vault::own().read(&label(id)).ok().flatten()
    } else {
        std::fs::read(id).ok()
    }
}
fn sum(p: &Pixels) -> u64 {
    p.bgra.as_chunks::<8>().0.iter().fold(p.w as u64 * 31 + p.h as u64, |h, c| (h.rotate_left(5) ^ u64::from_le_bytes(*c)).wrapping_mul(0x517c_c1b7_2722_0a95))
}
/// What is known about one of ours as it is now.
pub fn measure(id: &str) -> Option<Picture> {
    let b = read(id).filter(|_| own_picture(id))?;
    let p = image::decode(&b, 0).ok()?;
    Some(Picture { w: p.w, h: p.h, bytes: b.len() as u64, shot: false })
}
/// Keep a picture. The same one gets the same name, so copying it twice keeps it once.
pub fn keep(vault: &Vault, p: &Pixels, png: &[u8]) -> Option<String> {
    keep_in(FOLDER, vault, p, png)
}
/// Large enough for a screen, and small enough to take along.
const NOTE_SIDE: u32 = 2048;
/// The same for a note.
pub fn keep_on_note(vault: &Vault, p: &Pixels) -> Option<String> {
    let mut png = image::png(p).ok()?;
    let mut small = None;
    if p.w.max(p.h) > NOTE_SIDE {
        small = image::decode(&png, NOTE_SIDE).ok();
        png = image::png(small.as_ref()?).ok()?;
    }
    let p = small.as_ref().unwrap_or(p);
    // A photo is much smaller as one. Drawings and letters stay as sharp as they are.
    let solid = p.bgra.as_chunks::<4>().0.iter().all(|q| q[3] == 255);
    let b = solid.then_some(p).and_then(|p| image::jpeg(p).ok()).filter(|j| j.len() * 2 < png.len()).unwrap_or(png);
    keep_in(NOTE_PICTURES, vault, &image::decode(&b, 0).ok()?, &b)
}
/// One that was on a note before stays as it is, so it does not become worse on the way.
pub fn keep_again(vault: &Vault, b: &[u8]) -> Option<String> {
    let p = image::decode(b, 0).ok()?;
    if p.w.max(p.h) <= NOTE_SIDE && (image::is_png(b) || image::is_jpeg(b)) {
        return keep_in(NOTE_PICTURES, vault, &p, b);
    }
    keep_on_note(vault, &p)
}
/// A file of the user, or what is in one.
pub fn for_note(path: &str) -> Option<Pixels> {
    image::load(path, NOTE_SIDE).ok()
}
fn keep_in(folder: &str, vault: &Vault, p: &Pixels, png: &[u8]) -> Option<String> {
    let label = |id: &str| label_in(folder, id);
    let own = sum(p);
    for n in 0..100 {
        let id = format!("{:016x}", own.wrapping_add(n));
        match vault.read(&label(&id)).ok()? {
            Some(b) if b == png || image::decode(&b, 0).is_ok_and(|b| sum(&b) == own) => return Some(id),
            // Somebody has drawn on that one, and it stays as it is.
            Some(_) => {}
            None => return vault.write(&label(&id), png).ok().map(|_| id),
        }
    }
    None
}
/// What a picture is called wherever it goes.
pub fn name(i: &StashItem) -> String {
    let what = if i.shot() { smooth_core::i18n::tr("Screenshot") } else { smooth_core::i18n::tr("Picture") };
    format!("{what} {}.png", smooth_core::date::stamp(util::to_local(i.at)))
}

/// Save a copy for the user under a name that is still free.
pub fn save_as(dir: &Path, name: &str, png: &[u8]) -> Option<PathBuf> {
    let (stem, end) = name.rsplit_once('.')?;
    let mut paths = (1..1000).map(|n| dir.join(if n == 1 { name.to_string() } else { format!("{stem} ({n}).{end}") }));
    paths.find_map(|p| {
        use std::io::Write;
        match std::fs::File::create_new(&p) {
            Ok(mut f) => Some(f.write_all(png).is_ok().then_some(p)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None,
            Err(_) => Some(None),
        }
    })?
}

/// How long another program has for reading a file it was given.
const TIME: Duration = Duration::from_secs(3600);

/// Where the files are while they are lent. The floating clipboard has a folder of its own, and so have the notes.
pub fn lent_by(vault: &Vault, role: Role) -> PathBuf {
    std::env::temp_dir().join(vault.alias(match role {
        Role::Board => "lent by the board",
        r if r.notes() => "lent by the notes",
        _ => "lent",
    }))
}
/// Nothing that was lent is to stay, whoever uses it.
pub fn take_back(vault: &Vault) {
    for r in [Role::Shell, Role::Board, Role::Notes] {
        let _ = std::fs::remove_dir_all(lent_by(vault, r));
    }
}

struct Lent {
    /// Where it is kept.
    folder: &'static str,
    id: String,
    path: PathBuf,
    /// When it was written last, and how large it was.
    looks: Option<(SystemTime, u64)>,
    since: Instant,
    /// Somebody draws on it, and may save it at any time.
    edited: bool,
    /// The note it is on is locked by now, so it goes as soon as the other program lets go of it.
    over: bool,
}
pub struct Lending {
    dir: PathBuf,
    out: Vec<Lent>,
}
fn looks(p: &Path) -> Option<(SystemTime, u64)> {
    let m = p.metadata().ok()?;
    Some((m.modified().ok()?, m.len()))
}

impl Lending {
    pub fn new(dir: PathBuf) -> Lending {
        Lending { dir, out: vec![] }
    }
    /// Whether something is lent, or was left behind.
    pub fn any(&self) -> bool {
        self.dir.exists()
    }
    fn folder(&self, vault: &Vault, id: &str) -> PathBuf {
        self.dir.join(vault.alias(id))
    }
    /// The path of a file with that picture in it.
    pub fn lend(&mut self, vault: &Vault, id: &str, name: &str, edit: bool) -> Option<String> {
        if let Some(l) = self.out.iter_mut().find(|l| l.id == id && l.path.exists()) {
            (l.since, l.edited) = (Instant::now(), l.edited || edit);
            return Some(l.path.to_string_lossy().into_owned());
        }
        let png = vault.read(&label(id)).ok()??;
        self.hand_out(vault, FOLDER, id, name, edit, &png)
    }
    /// The same with a picture on a note.
    pub fn lend_from_note(&mut self, vault: &Vault, id: &str) -> Option<String> {
        if let Some(l) = self.out.iter_mut().find(|l| l.id == id && l.path.exists()) {
            (l.since, l.over) = (Instant::now(), false);
            return Some(l.path.to_string_lossy().into_owned());
        }
        let png = vault.read(&label_in(NOTE_PICTURES, id)).ok()??;
        self.hand_out(vault, NOTE_PICTURES, id, &format!("{}.{}", smooth_core::i18n::tr("Picture"), if image::is_jpeg(&png) { "jpg" } else { "png" }), false, &png)
    }
    fn hand_out(&mut self, vault: &Vault, folder: &'static str, id: &str, name: &str, edit: bool, png: &[u8]) -> Option<String> {
        let dir = self.folder(vault, id);
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join(name);
        std::fs::write(&path, png).ok()?;
        let text = path.to_string_lossy().into_owned();
        self.out.push(Lent { folder, id: id.into(), looks: looks(&path), path, since: Instant::now(), edited: edit, over: false });
        Some(text)
    }
    /// These pictures of notes are not to be seen any more. Tells whether one of them is lent.
    pub fn is_over(&mut self, ids: &[String]) -> bool {
        let mut any = false;
        for l in self.out.iter_mut().filter(|l| l.folder == NOTE_PICTURES && ids.contains(&l.id)) {
            (l.over, any) = (true, true);
        }
        any
    }
    /// Look after what is lent: a picture somebody has drawn on takes the place of the one before, and files nobody needs any
    /// more go. Tells which ones have changed. `end`: this program is about to end.
    pub fn look(&mut self, vault: &Vault, end: bool) -> Vec<(String, Picture)> {
        let mut changed = vec![];
        self.out.retain_mut(|l| {
            let now = looks(&l.path);
            if now.is_none() {
                return false;
            }
            if now != l.looks {
                match redrawn(vault, l.folder, &l.id, &l.path) {
                    Some(p) => {
                        changed.push((l.id.clone(), p));
                        (l.looks, l.since) = (now, Instant::now());
                    }
                    // It may be on its way to the disk right now.
                    None => return true,
                }
            }
            // What is still open in an editor is looked at again at the next start.
            if if end { l.edited } else { !l.over && l.since.elapsed() < TIME } {
                return true;
            }
            if std::fs::remove_file(&l.path).is_err() && l.over && !end {
                return true;
            }
            let _ = l.path.parent().map(std::fs::remove_dir);
            false
        });
        let _ = std::fs::remove_dir(&self.dir);
        changed
    }
    /// At the start: the copy before this one may have left something behind, perhaps with new drawings.
    pub fn leftovers<'a>(&self, vault: &Vault, ids: impl Iterator<Item = &'a str>) -> Vec<(String, Picture)> {
        if !self.any() {
            return vec![];
        }
        let mut changed = vec![];
        for id in ids {
            for f in std::fs::read_dir(self.folder(vault, id)).into_iter().flatten().flatten() {
                if std::fs::read(f.path()).ok() != vault.read(&label(id)).ok().flatten() {
                    changed.extend(redrawn(vault, FOLDER, id, &f.path()).map(|p| (id.to_string(), p)));
                }
            }
        }
        let _ = std::fs::remove_dir_all(&self.dir);
        changed
    }
}
fn redrawn(vault: &Vault, folder: &str, id: &str, path: &Path) -> Option<Picture> {
    let b = std::fs::read(path).ok()?;
    let p = image::decode(&b, 0).ok()?;
    vault.write(&label_in(folder, id), &b).ok()?;
    Some(Picture { w: p.w, h: p.h, bytes: b.len() as u64, shot: false })
}

/// Versions before 0.7 had a folder of plain pictures. The ones that are still in the list move in, and get a new name.
/// `None`: something is in the way, so the folder has to stay for now.
pub fn move_in(vault: &Vault, dir: &Path, listed: &[String]) -> Option<Vec<(String, String)>> {
    let mut moved = vec![];
    for old in listed.iter().filter(|p| Path::new(p).starts_with(dir)) {
        let path = Path::new(old);
        // `stash\<sum>\Picture.png`, and `stash\<sum>.png` before 0.4
        let parts = [path.file_stem(), path.parent().and_then(|p| p.file_name())];
        let id = parts.into_iter().flatten().map(|p| p.to_string_lossy().into_owned()).find(|p| own_picture(p)).unwrap_or_else(|| util::sha256(old.as_bytes())[..16].to_string());
        match std::fs::read(path) {
            Ok(b) => vault.write(&label(&id), &b).ok()?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return None,
        }
        moved.push((old.clone(), id));
    }
    Some(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(PathBuf, Vault);
    impl Home {
        fn new(what: &str) -> Home {
            crate::render::stay();
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            }
            let p = std::env::temp_dir().join(format!("lend-{what}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            let v = Vault::at(p.join("new"), p.join("old"), b"x".to_vec());
            Home(p, v)
        }
    }
    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn png(w: u32) -> Vec<u8> {
        image::png(&Pixels { w, h: 2, bgra: vec![255; w as usize * 8] }).unwrap()
    }
    const ID: &str = "0123456789abcdef";

    #[test]
    fn a_picture_is_lent_and_comes_back_with_what_was_drawn_on_it() {
        let Home(dir, v) = &Home::new("draw");
        v.write(&label(ID), &png(3)).unwrap();
        let mut l = Lending::new(dir.join("lent"));
        let path = l.lend(v, ID, "Screenshot 1.png", true).unwrap();
        assert!(path.ends_with("Screenshot 1.png") && std::fs::read(&path).unwrap() == png(3));
        assert_eq!(l.lend(v, ID, "Screenshot 1.png", false), Some(path.clone()), "the same file");
        assert!(l.look(v, false).is_empty() && Path::new(&path).exists());
        // Half a file is no picture yet.
        std::fs::write(&path, &png(5)[..20]).unwrap();
        assert!(l.look(v, false).is_empty());
        std::fs::write(&path, png(5)).unwrap();
        let changed = l.look(v, false);
        assert_eq!((changed.len(), changed[0].0.as_str(), changed[0].1.w), (1, ID, 5));
        assert_eq!(v.read(&label(ID)).unwrap().unwrap(), png(5));
        // It is still open when Smooth ends, and is saved after that.
        assert!(l.look(v, true).is_empty() && Path::new(&path).exists());
        std::fs::write(&path, png(7)).unwrap();
        let next = Lending::new(dir.join("lent"));
        assert_eq!(next.leftovers(v, [ID].into_iter())[0].1.w, 7);
        assert!(!dir.join("lent").exists());
    }
    /// They are smaller than what a camera makes, and apart from what was copied.
    #[test]
    fn a_picture_on_a_note_is_kept_and_lent() {
        let Home(dir, v) = &Home::new("note");
        let id = keep_on_note(v, &Pixels { w: 3000, h: 2, bgra: vec![9; 24_000] }).unwrap();
        assert!(own_picture(&id) && !v.exists(&label(&id)));
        let kept = v.read(&label_in(NOTE_PICTURES, &id)).unwrap().unwrap();
        assert!(image::decode(&kept, 0).unwrap().w <= NOTE_SIDE);
        let mut l = Lending::new(dir.join("lent"));
        let path = l.lend_from_note(v, &id).unwrap();
        assert_eq!(l.lend_from_note(v, &id), Some(path.clone()));
        std::fs::write(&path, png(5)).unwrap();
        l.look(v, false);
        assert_eq!(v.read(&label_in(NOTE_PICTURES, &id)).unwrap().unwrap(), png(5), "what was drawn on it is on the note");
        assert_eq!(l.lend_from_note(v, "fedcba9876543210"), None);
        // The note is locked while another program still has the file.
        let held = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::File::options().read(true), 1).open(&path).unwrap();
        assert!(!l.is_over(&["other".into()]) && l.is_over(std::slice::from_ref(&id)));
        l.look(v, false);
        assert!(Path::new(&path).exists());
        drop(held);
        l.look(v, false);
        assert!(!Path::new(&path).exists() && !dir.join("lent").exists());
    }
    #[test]
    fn a_photo_on_a_note_takes_little_room_and_stays_as_it_is() {
        let Home(_, v) = &Home::new("photo");
        let mut n = 7u32;
        let mut grain = || {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (n >> 16) as u8 % 24
        };
        let bgra: Vec<u8> = (0..400 * 300).flat_map(|i| [(i / 700) as u8 + grain(), (i % 400 / 2) as u8 + grain(), 90 + grain(), 255]).collect();
        let photo = Pixels { w: 400, h: 300, bgra };
        let id = keep_on_note(v, &photo).unwrap();
        let kept = v.read(&label_in(NOTE_PICTURES, &id)).unwrap().unwrap();
        assert!(image::is_jpeg(&kept) && kept.len() * 2 < image::png(&photo).unwrap().len());
        assert_eq!(keep_again(v, &kept), Some(id), "it comes back from a file");
        // What can be seen through, or is drawn, is no photo.
        let clear = Pixels { bgra: photo.bgra.as_chunks::<4>().0.iter().flat_map(|q| [q[0] / 2, q[1] / 2, q[2] / 2, 128]).collect(), ..photo };
        for p in [clear, Pixels { w: 400, h: 300, bgra: vec![255; 400 * 300 * 4] }] {
            let id = keep_on_note(v, &p).unwrap();
            assert!(image::is_png(&v.read(&label_in(NOTE_PICTURES, &id)).unwrap().unwrap()));
        }
    }
    #[test]
    fn the_same_picture_is_kept_once() {
        let Home(_, v) = &Home::new("once");
        let points = |c: u8| Pixels { w: 4, h: 2, bgra: vec![c; 32] };
        let of = |p: &Pixels| keep(v, p, &image::png(p).unwrap()).unwrap();
        let id = of(&points(255));
        assert!(own_picture(&id) && of(&points(255)) == id && of(&points(0)) != id);
        // With something drawn on it, it is another picture than the one that is copied again.
        v.write(&label(&id), &png(9)).unwrap();
        let again = of(&points(255));
        assert!(again != id && of(&points(255)) == again);
        assert_eq!(v.read(&label(&id)).unwrap().unwrap(), png(9));
    }
    #[test]
    fn nothing_lent_outlives_the_program() {
        let Home(dir, v) = &Home::new("end");
        v.write(&label(ID), &png(3)).unwrap();
        let mut l = Lending::new(dir.join("lent"));
        assert!(l.lend(v, "ffffffffffffffff", "x.png", false).is_none(), "there is no such picture");
        let path = l.lend(v, ID, "Picture.png", false).unwrap();
        l.look(v, true);
        assert!(!Path::new(&path).exists() && !dir.join("lent").exists());
    }
    #[test]
    fn saving_never_replaces_anything() {
        let Home(dir, _) = &Home::new("save");
        let of = |b: &[u8]| save_as(dir, "Picture 1.png", b).map(|p| p.file_name().unwrap().to_string_lossy().into_owned());
        assert_eq!((of(b"a").as_deref(), of(b"b").as_deref()), (Some("Picture 1.png"), Some("Picture 1 (2).png")));
        assert_eq!(std::fs::read(dir.join("Picture 1.png")).unwrap(), b"a");
        assert_eq!(save_as(&dir.join("nowhere"), "x.png", b"a"), None);
    }
    #[test]
    fn plain_pictures_move_in() {
        let Home(dir, v) = &Home::new("move");
        let old = dir.join("old").join("stash");
        std::fs::create_dir_all(old.join(ID)).unwrap();
        let (a, b, gone) = (old.join(ID).join("Picture 1.png"), old.join("fedcba9876543210.png"), old.join("1111111111111111.png"));
        std::fs::write(&a, png(3)).unwrap();
        std::fs::write(&b, png(4)).unwrap();
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let listed = [text(&a), text(&b), text(&gone), ID.into(), "C:\\mine.png".into()];
        let moved = move_in(v, &old, &listed).unwrap();
        assert_eq!(moved, [(text(&a), ID.to_string()), (text(&b), "fedcba9876543210".into()), (text(&gone), "1111111111111111".into())]);
        assert_eq!((v.read(&label(ID)).unwrap(), v.read(&label("fedcba9876543210")).unwrap()), (Some(png(3)), Some(png(4))));
    }
}
