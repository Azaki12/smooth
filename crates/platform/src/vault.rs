//! What Smooth keeps for itself, and the only way to it.
//!
//! Everything is encrypted with AES-256-GCM under a random key, which Windows keeps for this user of this computer (DPAPI).
//! Files are asked for by a label. What they are called on the disk follows from the label, the user and the computer, so
//! that neither a name nor a folder says what is inside or whose it is.
//!
//! Versions before 0.7 had plain files. They are taken over when they are read, and `retire` removes them.
use serde::{de::DeserializeOwned, Serialize};
use smooth_core::store;
use std::collections::HashSet;
use std::io::{Error, Result, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};
use windows::core::{HRESULT, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Cryptography::*;
use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

/// The first byte of what is encrypted, for the day it has to look different.
const FORM: u8 = 1;
const NONCE: usize = 12;
const TAG: usize = 16;

pub struct Vault {
    dir: PathBuf,
    /// Where the plain files of old versions are.
    old: PathBuf,
    /// What only this user on this computer has. Not a secret, but different everywhere.
    device: Vec<u8>,
    key: Mutex<Option<[u8; 32]>>,
    /// Labels that could not be read. Nothing may replace them before they were.
    unread: Mutex<HashSet<String>>,
    writing: Mutex<()>,
}

/// That of this user, or of the folder `SMOOTH_HOME` names.
pub fn own() -> &'static Vault {
    static OWN: OnceLock<Vault> = OnceLock::new();
    OWN.get_or_init(|| {
        let device = crate::util::device();
        let old = crate::util::data_dir();
        if std::env::var_os("SMOOTH_HOME").is_some() {
            return Vault::at(old.clone(), old, device);
        }
        let base = old.parent().map(Path::to_path_buf).unwrap_or_else(std::env::temp_dir);
        Vault::at(base.join(name(&device, "home")), old, device)
    })
}

/// One in a folder of its own, for a tool that keeps something for this user. `SMOOTH_HOME` does not change where it is.
pub fn separate(purpose: &str) -> Vault {
    let device = crate::util::device();
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = base.join(name(&device, purpose));
    Vault::at(dir.clone(), dir.join(name(&device, "none")), device)
}

/// HMAC-SHA-256
fn mac(key: &[u8], text: &[u8]) -> [u8; 32] {
    let mut out = [0; 32];
    let r = unsafe { BCryptHash(BCRYPT_HMAC_SHA256_ALG_HANDLE, Some(key), text, &mut out) };
    // It is a part of Windows. Going on without it would give every file the same name.
    assert!(r.is_ok(), "no hash: {r:?}");
    out
}
/// Like the many folders and files Windows programs leave behind.
fn name(device: &[u8], label: &str) -> String {
    let h: String = mac(device, label.as_bytes())[..16].iter().map(|b| format!("{b:02x}")).collect();
    format!("{{{}-{}-{}-{}-{}}}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}
fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0; N];
    unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok()?;
    Ok(b)
}

struct Aes(BCRYPT_KEY_HANDLE);
impl Aes {
    fn new(key: &[u8; 32]) -> Result<Aes> {
        let mut h = BCRYPT_KEY_HANDLE::default();
        unsafe { BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut h, None, key, 0) }.ok()?;
        Ok(Aes(h))
    }
}
impl Drop for Aes {
    fn drop(&mut self) {
        unsafe {
            let _ = BCryptDestroyKey(self.0);
        }
    }
}
fn mode(nonce: &mut [u8; NONCE], label: &mut [u8], tag: &mut [u8; TAG]) -> BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
    BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
        cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
        dwInfoVersion: 1,
        pbNonce: nonce.as_mut_ptr(),
        cbNonce: NONCE as u32,
        pbAuthData: label.as_mut_ptr(),
        cbAuthData: label.len() as u32,
        pbTag: tag.as_mut_ptr(),
        cbTag: TAG as u32,
        ..Default::default()
    }
}
/// A nonce, what was encrypted, and the tag that shows whether anybody changed it or meant it for another label.
fn seal(key: &[u8; 32], label: &str, plain: &[u8]) -> Result<Vec<u8>> {
    let aes = Aes::new(key)?;
    let mut nonce = random::<NONCE>()?;
    let (mut tag, mut about) = ([0; TAG], label.as_bytes().to_vec());
    let mut text = Vec::with_capacity(plain.len() + 1);
    text.push(FORM);
    text.extend_from_slice(plain);
    let mut out = vec![0; NONCE + text.len() + TAG];
    out[..NONCE].copy_from_slice(&nonce);
    let info = mode(&mut nonce, &mut about, &mut tag);
    let mut n = 0;
    // SAFETY: all that `info` points to lives until the end of this function.
    unsafe { BCryptEncrypt(aes.0, Some(&text), Some(&info as *const _ as _), None, Some(&mut out[NONCE..NONCE + text.len()]), &mut n, BCRYPT_FLAGS(0)) }.ok()?;
    out[NONCE + text.len()..].copy_from_slice(&tag);
    Ok(out)
}
fn open(key: &[u8; 32], label: &str, sealed: &[u8]) -> Option<Vec<u8>> {
    let aes = Aes::new(key).ok()?;
    let (nonce, rest) = sealed.split_first_chunk::<NONCE>()?;
    let (text, tag) = rest.split_last_chunk::<TAG>()?;
    let (mut nonce, mut tag, mut about) = (*nonce, *tag, label.as_bytes().to_vec());
    let info = mode(&mut nonce, &mut about, &mut tag);
    let mut out = vec![0; text.len()];
    let mut n = 0;
    // SAFETY: as above.
    unsafe { BCryptDecrypt(aes.0, Some(text), Some(&info as *const _ as _), None, Some(&mut out), &mut n, BCRYPT_FLAGS(0)) }.ok().ok()?;
    (out.first() == Some(&FORM)).then(|| out.split_off(1))
}

fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as _ }
}
fn taken(b: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    unsafe {
        let v = std::slice::from_raw_parts(b.pbData, b.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(b.pbData as _)));
        v
    }
}
/// Only this user can undo it, and only on this computer.
fn protect(b: &[u8], salt: &[u8]) -> Result<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe { CryptProtectData(&blob(b), PCWSTR::null(), Some(&blob(salt)), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)? };
    Ok(taken(out))
}
/// `None`: this will never work, because it belongs to somebody else or is broken.
fn unprotect(b: &[u8], salt: &[u8]) -> Result<Option<Vec<u8>>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    match unsafe { CryptUnprotectData(&blob(b), None, Some(&blob(salt)), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) } {
        Ok(()) => Ok(Some(taken(out))),
        Err(e) if [ERROR_INVALID_DATA.to_hresult(), NTE_BAD_KEY_STATE, NTE_BAD_DATA, HRESULT::from_win32(ERROR_INVALID_PARAMETER.0)].contains(&e.code()) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn modified(p: &Path) -> Option<SystemTime> {
    p.metadata().ok()?.modified().ok()
}
/// Move it there, unless there is something already.
fn place(from: &Path, to: &Path) -> Result<()> {
    unsafe { MoveFileExW(PCWSTR(wide(from).as_ptr()), PCWSTR(wide(to).as_ptr()), MOVEFILE_WRITE_THROUGH)? };
    Ok(())
}
fn wide(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str().encode_wide().chain([0]).collect()
}

impl Vault {
    pub fn at(dir: PathBuf, old: PathBuf, device: Vec<u8>) -> Vault {
        Vault { dir, old, device, key: Mutex::default(), unread: Mutex::default(), writing: Mutex::default() }
    }
    /// `pictures/1` is in a folder with all the others that begin with `pictures/`.
    fn path(&self, label: &str) -> PathBuf {
        let dir = label.split_once('/').map_or(self.dir.clone(), |(folder, _)| self.dir.join(name(&self.device, folder)));
        dir.join(name(&self.device, label))
    }
    /// Where something goes that nobody could make sense of.
    fn aside(&self, label: &str) -> PathBuf {
        self.path(label).with_file_name(name(&self.device, &format!("aside of {label}")))
    }
    fn plain(&self, label: &str) -> Option<PathBuf> {
        (!label.contains('/')).then(|| self.old.join(label))
    }

    fn key(&self) -> Result<[u8; 32]> {
        let mut kept = self.key.lock().unwrap();
        if let Some(k) = *kept {
            return Ok(k);
        }
        let (path, salt) = (self.path("key"), mac(&self.device, b"salt"));
        // Several copies of the program may begin at the same time, and all of them have to end up with the same key.
        let mut last = Error::other("no key");
        for round in 0..8 {
            let there = match store::bytes(&path) {
                Ok(b) => b,
                Err(e) => {
                    // Another copy is putting it there.
                    last = e;
                    std::thread::sleep(Duration::from_millis(10 << round.min(4)));
                    continue;
                }
            };
            if let Some(b) = there {
                if let Some(k) = unprotect(&b, &salt)?.and_then(|k| k.try_into().ok()) {
                    *kept = Some(k);
                    return Ok(k);
                }
                let aside = self.aside("key");
                std::fs::rename(&path, &aside)?;
                if std::fs::read(&aside).is_ok_and(|now| now != b) {
                    // Another copy has replaced the broken one in the meantime, and that one is good.
                    let _ = place(&aside, &path);
                    continue;
                }
            }
            std::fs::create_dir_all(&self.dir)?;
            let new = self.beside(&path);
            write_through(&new, &protect(&random::<32>()?, &salt)?)?;
            // Fails if there is one by now.
            let _ = place(&new, &path);
            let _ = std::fs::remove_file(&new);
        }
        Err(last)
    }
    /// A name for the time of writing. No two writers may have the same, or one would put half of what the other wrote in place.
    fn beside(&self, path: &Path) -> PathBuf {
        let mut n = path.as_os_str().to_owned();
        static NEXT: AtomicU32 = AtomicU32::new(0);
        n.push(format!("~{:x}{:x}", std::process::id(), NEXT.fetch_add(1, SeqCst)));
        n.into()
    }

    /// `None`: there is no such thing. An error: there is, but it cannot be read now. Until it can, nothing replaces it.
    pub fn read(&self, label: &str) -> Result<Option<Vec<u8>>> {
        let r = self.look(label);
        let mut unread = self.unread.lock().unwrap();
        if r.is_err() {
            unread.insert(label.into());
        } else {
            unread.remove(label);
        }
        r
    }
    fn look(&self, label: &str) -> Result<Option<Vec<u8>>> {
        let path = self.path(label);
        // Left by an old version, or by one that somebody went back to.
        if let Some(old) = self.plain(label).filter(|o| modified(o).is_some_and(|t| modified(&path).is_none_or(|s| t > s))) {
            if let Some(b) = store::bytes(&old)? {
                self.put(label, &b)?;
                return Ok(Some(b));
            }
        }
        let Some(sealed) = store::bytes(&path)? else { return Ok(None) };
        let plain = open(&self.key()?, label, &sealed);
        if plain.is_none() {
            // Broken, or of another user. Perhaps somebody can still do something with it.
            std::fs::rename(&path, self.aside(label))?;
        }
        Ok(plain)
    }
    pub fn write(&self, label: &str, plain: &[u8]) -> Result<()> {
        if self.unread.lock().unwrap().contains(label) {
            return Err(Error::other("what is there has not been read yet"));
        }
        self.put(label, plain)
    }
    fn put(&self, label: &str, plain: &[u8]) -> Result<()> {
        let sealed = seal(&self.key()?, label, plain)?;
        self.replace(&self.path(label), &sealed)
    }
    fn replace(&self, path: &Path, sealed: &[u8]) -> Result<()> {
        let _one = self.writing.lock().unwrap();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let new = self.beside(path);
        write_through(&new, sealed)?;
        let mut done = std::fs::rename(&new, path);
        for wait in [20, 60, 150] {
            if done.is_ok() {
                break;
            }
            // Somebody is reading it.
            std::thread::sleep(Duration::from_millis(wait));
            done = std::fs::rename(&new, path);
        }
        done.inspect_err(|_| drop(std::fs::remove_file(&new)))
    }
    /// Do something while no other copy of the program does the same: reading, changing and writing in one go.
    pub fn turn<R>(&self, f: impl FnOnce() -> R) -> R {
        unsafe {
            let m = CreateMutexW(None, false, &HSTRING::from(format!("Local\\{}", self.alias("turn"))));
            // Whoever takes longer than that has other troubles.
            let got = m.as_ref().is_ok_and(|m| matches!(WaitForSingleObject(*m, 3000), WAIT_OBJECT_0 | WAIT_ABANDONED));
            let r = f();
            if let Ok(m) = m {
                if got {
                    let _ = ReleaseMutex(m);
                }
                let _ = CloseHandle(m);
            }
            r
        }
    }
    /// As text, whatever editor an old plain file came from.
    pub fn text(&self, label: &str) -> Result<Option<String>> {
        Ok(self.read(label)?.map(|b| store::text(&b)))
    }
    /// The default if there is nothing. What makes no sense is set aside.
    pub fn load<T: DeserializeOwned + Default>(&self, label: &str) -> Result<T> {
        let Some(t) = self.text(label)? else { return Ok(T::default()) };
        Ok(serde_json::from_str(&t).unwrap_or_else(|_| {
            self.set_aside(label);
            T::default()
        }))
    }
    pub fn save<T: Serialize>(&self, label: &str, value: &T) -> Result<()> {
        self.write(label, &serde_json::to_vec(value)?)
    }
    /// The next save would replace it, and somebody may still want it.
    pub fn set_aside(&self, label: &str) {
        if let Ok(b) = std::fs::read(self.path(label)) {
            if let Some(plain) = self.key().ok().and_then(|k| open(&k, label, &b)) {
                self.keep_aside(label, &plain);
            }
        }
    }
    fn keep_aside(&self, label: &str, plain: &[u8]) -> bool {
        let sealed = self.key().and_then(|k| seal(&k, &format!("aside of {label}"), plain));
        sealed.and_then(|s| self.replace(&self.aside(label), &s)).is_ok()
    }
    /// Whether something was there that nobody could make sense of.
    pub fn has_aside(&self, label: &str) -> bool {
        self.aside(label).exists()
    }
    pub fn forget_aside(&self, label: &str) {
        let _ = std::fs::remove_file(self.aside(label));
        if let Some(old) = self.plain(label) {
            let _ = std::fs::remove_file(old.with_extension("bad"));
        }
    }
    /// When that was written of which something was set aside, in seconds since 1970. `None` if nothing was.
    pub fn aside_written(&self, label: &str) -> Option<i64> {
        Some(modified(&self.aside(label))?.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs() as i64)
    }
    pub fn exists(&self, label: &str) -> bool {
        self.path(label).exists() || self.plain(label).is_some_and(|p| p.exists())
    }
    /// When it was written, in seconds since 1970.
    pub fn written(&self, label: &str) -> Option<i64> {
        let t = [Some(self.path(label)), self.plain(label)].into_iter().flatten().filter_map(|p| modified(&p)).max()?;
        Some(t.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs() as i64)
    }
    /// Its file, for tests that damage it.
    #[doc(hidden)]
    pub fn place_of(&self, label: &str) -> PathBuf {
        self.path(label)
    }
    /// When each of these was written, precisely enough to notice every change.
    pub fn stamps(&self, labels: &[&str]) -> Vec<Option<SystemTime>> {
        labels.iter().map(|l| modified(&self.path(l))).collect()
    }
    pub fn remove(&self, label: &str) {
        let _ = std::fs::remove_file(self.path(label));
        if let Some(p) = self.plain(label) {
            let _ = std::fs::remove_file(p);
        }
        self.unread.lock().unwrap().remove(label);
    }

    /// Remove what is in the folder of these labels and is not one of them, unless it is newer than that.
    pub fn sweep(&self, folder: &str, keep: &[String], before: SystemTime) {
        let keep: HashSet<_> = keep.iter().map(|k| self.path(k)).collect();
        for p in files(&self.dir.join(name(&self.device, folder))) {
            if !keep.contains(&p) && modified(&p).is_some_and(|t| t < before) {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    /// The plain files of old versions go, once what is in them is here. `kept` are the labels of what somebody would miss.
    pub fn retire(&self, kept: &[&str]) {
        for label in kept {
            let old = self.old.join(label);
            // What an old version has set aside is still somebody's.
            for bad in [old.with_extension("bad"), old.with_extension("broken.toml")] {
                if std::fs::read(&bad).is_ok_and(|b| self.keep_aside(label, &b)) {
                    let _ = std::fs::remove_file(bad);
                }
            }
            if old.exists() && matches!(self.read(label), Ok(Some(_))) {
                let _ = std::fs::remove_file(&old);
            }
            let _ = std::fs::remove_file(old.with_extension("tmp"));
        }
        for f in ["crash.txt", "claude.json", "claude.tmp", "timer.json", "timer.tmp", "update.tmp", "taskbar.tmp"] {
            let _ = std::fs::remove_file(self.old.join(f));
        }
        let _ = std::fs::remove_dir_all(self.old.join("calendars"));
        if self.old != self.dir {
            // Only goes if nothing is left in it.
            let _ = std::fs::remove_dir(&self.old);
        }
        // Left by a copy that ended while it was writing.
        let day_ago = SystemTime::now() - Duration::from_secs(86_400);
        for p in files(&self.dir) {
            let ours = p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('{') && n.to_string_lossy().contains("}~"));
            if ours && modified(&p).is_some_and(|t| t < day_ago) {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    /// Everything goes. Not for a folder somebody has chosen: more than ours may be in there.
    pub fn destroy(&self) {
        if self.dir != self.old {
            let _ = std::fs::remove_dir_all(&self.dir);
            let _ = std::fs::remove_dir_all(&self.old);
        }
    }
    /// Another name that says nothing, for a folder elsewhere.
    pub fn alias(&self, label: &str) -> String {
        name(&self.device, &format!("{}\n{label}", self.dir.display()))
    }
}
fn files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect()
}
fn write_through(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = std::fs::File::create(path)?;
    f.write_all(bytes)?;
    // Or a power cut could leave the name with nothing behind it.
    f.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    struct Home(PathBuf);
    impl Home {
        fn new(what: &str) -> Home {
            let p = std::env::temp_dir().join(format!("vault-{what}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(p.join("Smooth")).unwrap();
            Home(p)
        }
        fn vault(&self) -> Vault {
            self.of(b"this one")
        }
        fn of(&self, device: &[u8]) -> Vault {
            Vault::at(self.0.join(name(device, "home")), self.old(""), device.to_vec())
        }
        fn old(&self, f: &str) -> PathBuf {
            self.0.join("Smooth").join(f)
        }
        fn all(&self) -> Vec<PathBuf> {
            fn below(d: &Path) -> Vec<PathBuf> {
                std::fs::read_dir(d).into_iter().flatten().flatten().flat_map(|e| [vec![e.path()], below(&e.path())].concat()).collect()
            }
            below(&self.0)
        }
    }
    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    const SECRET: &[u8] = b"Dentist at three, and the gift for Ann";

    #[test]
    fn nothing_readable_gets_to_the_disk() {
        let h = Home::new("plain");
        let v = h.vault();
        v.write("todos.json", SECRET).unwrap();
        v.write("pictures/00ff", SECRET).unwrap();
        v.save("screen.json", &vec!["Firefox"]).unwrap();
        let files: Vec<_> = h.all().into_iter().filter(|p| p.is_file()).collect();
        assert_eq!(files.len(), 4, "with the key");
        for f in &files {
            let b = std::fs::read(f).unwrap();
            for word in [&SECRET[..7], b"gift", b"Firefox", b"Smooth", b"smooth", b"S\0m\0o\0o\0t\0h", b"todos", b"json"] {
                assert!(!b.windows(word.len()).any(|w| w == word), "{f:?} has {word:?}");
            }
        }
        assert_eq!(h.vault().read("todos.json").unwrap().as_deref(), Some(SECRET), "another copy of the program reads it");
        assert_eq!(h.vault().load::<Vec<String>>("screen.json").unwrap(), ["Firefox"]);
        // The same text looks different every time.
        let before = std::fs::read(v.path("todos.json")).unwrap();
        v.write("todos.json", SECRET).unwrap();
        assert_ne!(std::fs::read(v.path("todos.json")).unwrap()[..16], before[..16]);
    }
    #[test]
    fn names_say_nothing() {
        let labels = ["home", "key", "config.toml", "todos.json", "stash.json", "pictures", "pictures/1", "aside of stash.json"];
        let mut seen = HashSet::new();
        for l in labels {
            let n = name(b"a", l);
            assert!(n.len() == 38 && n.bytes().all(|b| b.is_ascii_hexdigit() || b"{}-".contains(&b)), "{n}");
            assert_eq!(n, name(b"a", l), "the same the next time");
            assert_ne!(n, name(b"b", l), "another one on another computer");
            assert!(seen.insert(n));
        }
        let h = Home::new("names");
        let v = h.vault();
        for l in ["config.toml", "pictures/1"] {
            v.write(l, SECRET).unwrap();
            let p = v.path(l).strip_prefix(&h.0).unwrap().to_string_lossy().to_lowercase();
            for word in ["smooth", "config", "toml", "picture", "key", "data", "."] {
                assert!(!p.contains(word), "{p}");
            }
        }
    }
    #[test]
    fn a_changed_or_exchanged_file_is_set_aside() {
        let h = Home::new("changed");
        let v = h.vault();
        for i in [0, NONCE + 3, usize::MAX] {
            v.write("a", SECRET).unwrap();
            let mut b = std::fs::read(v.path("a")).unwrap();
            let i = i.min(b.len() - 1);
            b[i] ^= 1;
            std::fs::write(v.path("a"), &b).unwrap();
            assert_eq!(v.read("a").unwrap(), None);
            assert_eq!(std::fs::read(v.aside("a")).unwrap(), b);
        }
        v.write("a", SECRET).unwrap();
        std::fs::copy(v.path("a"), v.path("b")).unwrap();
        assert_eq!(v.read("b").unwrap(), None, "it was meant for a");
        for b in [&b""[..], b"x", &[0; 28], b"{\"plain\": true}, or so somebody thought when they wrote it"] {
            std::fs::write(v.path("c"), b).unwrap();
            assert_eq!(v.read("c").unwrap(), None);
        }
        // Encrypted by somebody else.
        let key = random::<32>().unwrap();
        assert!(open(&key, "a", &seal(&key, "a", SECRET).unwrap()).is_some());
        assert!(open(&random::<32>().unwrap(), "a", &seal(&key, "a", SECRET).unwrap()).is_none());
    }
    #[test]
    fn a_lost_key_is_no_catastrophe() {
        let h = Home::new("key");
        let v = h.vault();
        v.write("a", SECRET).unwrap();
        std::fs::write(v.path("key"), b"not a key").unwrap();
        let v = h.vault();
        assert_eq!(v.read("a").unwrap(), None);
        v.write("a", b"new").unwrap();
        assert_eq!(h.vault().read("a").unwrap().as_deref(), Some(&b"new"[..]));
    }
    #[test]
    fn many_at_once_agree_on_a_key() {
        for round in 0..25 {
            let h = Home::new(&format!("many-{round}"));
            let ready = std::sync::Barrier::new(8);
            let write = |i: u32| {
                ready.wait();
                h.vault().write(&format!("{i}"), &i.to_le_bytes()).unwrap();
            };
            std::thread::scope(|s| (0..8).for_each(|i| drop(s.spawn(move || write(i)))));
            let v = h.vault();
            for i in 0..8u32 {
                assert_eq!(v.read(&format!("{i}")).unwrap().as_deref(), Some(&i.to_le_bytes()[..]));
            }
        }
    }
    #[test]
    fn what_was_not_read_is_not_replaced() {
        let h = Home::new("busy");
        h.vault().write("todos.json", SECRET).unwrap();
        let v = h.vault();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(v.path("todos.json")).unwrap();
        assert!(v.load::<Vec<String>>("todos.json").is_err());
        assert!(v.write("todos.json", b"[]").is_err());
        drop(lock);
        assert!(v.write("todos.json", b"[]").is_err(), "not even now: nobody has seen what is in it");
        assert_eq!(v.read("todos.json").unwrap().as_deref(), Some(SECRET));
        v.write("todos.json", b"[]").unwrap();
    }
    #[test]
    fn old_plain_files_move_in() {
        let h = Home::new("old");
        std::fs::write(h.old("todos.json"), b"\xef\xbb\xbf[\"Ann\"]").unwrap();
        std::fs::write(h.old("config.toml"), "tint = 1").unwrap();
        std::fs::write(h.old("events.bad"), "[\"lost\"]").unwrap();
        for f in ["crash.txt", "claude.json", "todos.tmp"] {
            std::fs::write(h.old(f), "x").unwrap();
        }
        std::fs::create_dir(h.old("calendars")).unwrap();
        std::fs::write(h.old("calendars").join("1.ics"), "x").unwrap();
        let v = h.vault();
        assert!(v.exists("todos.json"));
        assert_eq!(v.load::<Vec<String>>("todos.json").unwrap(), ["Ann"]);
        assert!(h.old("todos.json").exists(), "the version before this one may still need it");
        // Not asked for so far, so it moves in now.
        v.retire(&["todos.json", "config.toml", "events.json"]);
        assert!(!h.old("").exists(), "{:?}", h.all());
        let v = h.vault();
        assert_eq!(v.load::<Vec<String>>("todos.json").unwrap(), ["Ann"]);
        assert_eq!(v.text("config.toml").unwrap().as_deref(), Some("tint = 1"));
        assert!(v.aside("events.json").exists());
        assert!(!v.exists("events.json"));
    }
    #[test]
    fn a_version_somebody_went_back_to_is_not_forgotten() {
        let h = Home::new("back");
        let v = h.vault();
        v.write("todos.json", b"[\"old\"]").unwrap();
        std::fs::write(h.old("todos.json"), "[\"new\"]").unwrap();
        let later = SystemTime::now() + Duration::from_secs(5);
        std::fs::File::options().write(true).open(h.old("todos.json")).unwrap().set_modified(later).unwrap();
        assert_eq!(v.load::<Vec<String>>("todos.json").unwrap(), ["new"]);
        // An older plain one is no news.
        std::fs::File::options().write(true).open(h.old("todos.json")).unwrap().set_modified(SystemTime::UNIX_EPOCH).unwrap();
        v.write("todos.json", b"[\"newer\"]").unwrap();
        assert_eq!(v.load::<Vec<String>>("todos.json").unwrap(), ["newer"]);
        v.remove("todos.json");
        assert!(!v.exists("todos.json"), "neither of them");
    }
    #[test]
    fn what_makes_no_sense_is_set_aside() {
        let h = Home::new("sense");
        let v = h.vault();
        v.write("todos.json", b"{oops").unwrap();
        assert!(v.load::<Vec<String>>("todos.json").unwrap().is_empty());
        v.save("todos.json", &vec!["x"]).unwrap();
        assert!(v.aside("todos.json").exists());
        v.forget_aside("todos.json");
        assert!(!v.aside("todos.json").exists());
        assert_eq!(v.load::<Vec<String>>("todos.json").unwrap(), ["x"]);
    }
    #[test]
    fn pictures_nobody_knows_are_swept_out() {
        let h = Home::new("sweep");
        let v = h.vault();
        for l in ["pictures/1", "pictures/2", "todos.json"] {
            v.write(l, SECRET).unwrap();
        }
        v.sweep("pictures", &["pictures/1".into()], SystemTime::now() - Duration::from_secs(60));
        assert!(v.exists("pictures/2"), "too new to be sure");
        v.sweep("pictures", &["pictures/1".into()], SystemTime::now() + Duration::from_secs(1));
        assert!(v.exists("pictures/1") && !v.exists("pictures/2") && v.exists("todos.json"));
        v.destroy();
        assert_eq!(h.all().len(), 0);
    }
}
