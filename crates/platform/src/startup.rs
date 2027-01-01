//! What starts when somebody signs in, and the switches Task Manager has for it.
//!
//! Nothing here can change or delete an entry, a shortcut or a file. The switches for everybody on this computer are written by the helper only.
use crate::helper::{self, DONE, NO_ADMIN, REFUSED, SENSELESS};
use crate::util::{reg_drop, reg_set_bytes, reg_text, reg_typed, reg_values};
use crate::{apps, stats, util, wins};
use smooth_core::startup::{self as core, Ask, Change, Entry, Kept, Key, Place, Store, Undo};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::WindowsProgramming::DRIVE_REMOTE;
use windows::Win32::UI::Shell::{FOLDERID_CommonStartup, FOLDERID_Startup};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

/// The switches in the registry. Those of this user can be changed, and by the helper those for everybody.
pub struct Switches {
    at: String,
    common: HKEY,
    helps: bool,
}
impl Default for Switches {
    fn default() -> Switches {
        Switches { at: APPROVED.into(), common: HKEY_LOCAL_MACHINE, helps: false }
    }
}
impl Switches {
    fn path(&self, p: Place) -> (HKEY, String) {
        let (root, sub) = match p {
            Place::Run => (HKEY_CURRENT_USER, "Run"),
            Place::Folder => (HKEY_CURRENT_USER, "StartupFolder"),
            Place::AllRun => (self.common, "Run"),
            Place::AllRun32 => (self.common, "Run32"),
            Place::AllFolder => (self.common, "StartupFolder"),
        };
        (root, format!(r"{}\{sub}", self.at))
    }
    fn own(&self, k: &Key) -> std::result::Result<(HKEY, String), String> {
        if k.place.mine() != self.helps {
            Ok(self.path(k.place))
        } else {
            Err(Error::from(E_ACCESSDENIED).message())
        }
    }
}
impl Store for Switches {
    fn get(&self, k: &Key) -> std::result::Result<Kept, String> {
        let (root, path) = self.path(k.place);
        match reg_typed(root, &path, &k.name) {
            Ok(Some((kind, b))) => Ok(Kept::read(kind == REG_BINARY, &b)),
            Ok(None) => Ok(Kept::Nothing),
            Err(e) => Err(e.message()),
        }
    }
    fn set(&mut self, k: &Key, b: &[u8; 12]) -> std::result::Result<(), String> {
        let (root, path) = self.own(k)?;
        reg_set_bytes(root, &path, &k.name, b).map_err(|e| e.message())
    }
    fn remove(&mut self, k: &Key) -> std::result::Result<(), String> {
        let (root, path) = self.own(k)?;
        reg_drop(root, &path, &k.name).map_err(|e| e.message())
    }
}
impl Ask for Switches {
    /// Windows asks the person, and a second copy of this program does it and ends.
    fn ask(&mut self, all: &[Change]) -> std::result::Result<(), smooth_core::debloat::No> {
        // More than that nobody has. Of the rest it is said that it was not done.
        helper::ask(helper::STARTUP, &core::order(&all[..all.len().min(core::AT_ONCE)], util::sha256))
    }
}
/// The copy that runs as administrator: does what it was started for, and says how it went. `order` is all it gets to know.
pub(crate) fn help(order: &str) -> i32 {
    let Some(all) = core::ordered(order) else { return SENSELESS };
    if !helper::elevated() {
        return NO_ADMIN;
    }
    let (there, mut s) = (common(), Switches { helps: true, ..Default::default() });
    if all.iter().filter(|o| core::carry(&mut s, &there, util::sha256, o).is_err()).count() == 0 {
        DONE
    } else {
        REFUSED
    }
}
/// The entries for everybody. Only their names are read, and nothing of what they start.
pub fn common() -> Vec<Key> {
    let run = |p, path| reg_values(HKEY_LOCAL_MACHINE, path).into_iter().filter(|n| !n.is_empty()).map(move |n| Key::new(p, &n));
    let files = startup_files(Place::AllFolder).into_iter().map(|f| Key::new(Place::AllFolder, &f.0));
    run(Place::AllRun, RUN).chain(run(Place::AllRun32, RUN32)).chain(files).collect()
}

/// The current file time.
pub fn now() -> u64 {
    let t = unsafe { GetSystemTimeAsFileTime() };
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}

/// An entry as it is found: its name, and the program it starts.
fn found(p: Place) -> Vec<(Key, String)> {
    let run = |root, path: &str| {
        let var = |n: &str| std::env::var(n).ok();
        let there = |p: &str| !distant(p) && Path::new(p).is_file();
        let program = |name: &str| core::program(&reg_text(root, path, name)?, var, there).map(|e| whole(&e));
        reg_values(root, path).iter().filter(|n| !n.is_empty()).filter_map(|n| Some((Key::new(p, n), program(n)?))).collect()
    };
    match p {
        Place::Run => run(HKEY_CURRENT_USER, RUN),
        Place::AllRun => run(HKEY_LOCAL_MACHINE, RUN),
        Place::AllRun32 => run(HKEY_LOCAL_MACHINE, RUN32),
        Place::Folder | Place::AllFolder => startup_files(p)
            .into_iter()
            .map(|(name, path)| {
                let link = Path::new(&name).extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
                let to = link.then(|| apps::link_target(&path)).flatten();
                (Key::new(p, &name), to.map_or(path, |t| whole(&t)))
            })
            .collect(),
    }
}
/// The name and the path of what is in a Startup folder.
fn startup_files(p: Place) -> Vec<(String, String)> {
    let id = if p == Place::Folder { &FOLDERID_Startup } else { &FOLDERID_CommonStartup };
    let Some(all) = apps::known_dir(id).and_then(|d| std::fs::read_dir(d).ok()) else { return vec![] };
    let files = all.flatten().filter(|f| f.file_type().is_ok_and(|t| !t.is_dir()));
    files.map(|f| (f.file_name().to_string_lossy().into_owned(), f.path().to_string_lossy().into_owned())).filter(|f| core::counts(&f.0)).collect()
}
/// On another computer, which is not to be asked for anything.
fn distant(path: &str) -> bool {
    let drive = || path.get(..3).filter(|d| d.ends_with(r":\")).is_some_and(|d| unsafe { GetDriveTypeW(&HSTRING::from(d)) } == DRIVE_REMOTE);
    core::far(path) || drive()
}
/// A path with its folder, and without the eight letters names used to have.
fn whole(path: &str) -> String {
    if distant(path) {
        return path.into();
    }
    let mut b = [0u16; 1024];
    let mut path = path.to_string();
    unsafe {
        if !path.contains(['\\', '/']) {
            let n = SearchPathW(None, &HSTRING::from(&path), w!(".exe"), Some(&mut b), None) as usize;
            if n > 0 && n < b.len() {
                path = util::text(&b[..n]);
            }
        }
        if path.contains('~') {
            let n = GetLongPathNameW(&HSTRING::from(&path), Some(&mut b)) as usize;
            if n > 0 && n < b.len() {
                path = util::text(&b[..n]);
            }
        }
    }
    path
}
/// The link of a Store app is no file that could be opened, but it is there.
fn gone(path: &str) -> bool {
    path.contains('\\') && std::fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

/// The entries of this user, which can be switched without asking anybody.
pub fn keys() -> Vec<Key> {
    [Place::Run, Place::Folder].into_iter().flat_map(found).map(|f| f.0).collect()
}
/// What programs say about themselves. The first time somebody asks that, a virus scanner may read each of them from one end to the
/// other, so a few are asked at once.
fn names(paths: &[&str]) -> Vec<Option<String>> {
    const AT_ONCE: usize = 4;
    let next = AtomicUsize::new(0);
    let ask = || {
        let mut out = vec![];
        while let Some((i, p)) = Some(next.fetch_add(1, Relaxed)).and_then(|i| Some((i, paths.get(i)?))) {
            out.push((i, if distant(p) || core::hosts(p) { None } else { wins::described(p) }));
        }
        out
    };
    let mut out = vec![None; paths.len()];
    std::thread::scope(|s| {
        let all: Vec<_> = (0..AT_ONCE.min(paths.len())).map(|_| s.spawn(ask)).collect();
        for (i, name) in all.into_iter().flat_map(|t| t.join().unwrap_or_default()) {
            out[i] = name;
        }
    });
    out
}
/// The whole list. Slow; for a thread of its own.
pub fn list(s: &impl Store, undo: &Undo) -> Vec<Entry> {
    let all: Vec<(Key, String)> = Place::ALL.into_iter().flat_map(found).collect();
    let names = names(&all.iter().map(|a| a.1.as_str()).collect::<Vec<_>>());
    let running = stats::programs();
    let mut out: Vec<Entry> = vec![];
    for ((key, path), name) in all.into_iter().zip(names) {
        let is = s.get(&key).unwrap_or(Kept::Odd);
        let far = distant(&path);
        out.push(Entry {
            name: name.unwrap_or_else(|| core::plain(&key).to_string()),
            on: is.on(),
            now: if far { core::Now::Unknown } else { core::now(&path, &running) },
            gone: !far && gone(&path),
            back: undo.at(&key, is),
            far,
            path,
            key: Some(key),
        });
    }
    core::arrange(&mut out);
    out
}

/// Task Manager, at its page for this. That is how the system configuration of Windows opens it.
pub fn task_manager() -> bool {
    util::run(&util::system("Taskmgr.exe").to_string_lossy(), "/7 /Startup", false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A place of its own in the registry, gone with the test.
    struct Own(Switches);
    impl Own {
        fn new(name: &str) -> Own {
            Own(Switches { at: format!(r"Software\SmoothTest-startup-{name}-{}", std::process::id()), common: HKEY_CURRENT_USER, helps: false })
        }
    }
    impl Drop for Own {
        fn drop(&mut self) {
            util::reg_delete_tree(HKEY_CURRENT_USER, &self.0.at);
        }
    }

    #[test]
    fn the_switches_are_written_and_taken_out() {
        let mut o = Own::new("round");
        let keys = [Key::new(Place::Run, "Tide Table"), Key::new(Place::Folder, "مرفأ.lnk")];
        for k in &keys {
            assert_eq!(o.0.get(k), Ok(Kept::Nothing));
            // Nothing there to take out is no mistake.
            o.0.remove(k).unwrap();
            let Kept::Bytes(b) = Kept::new(false, now()) else { unreachable!() };
            o.0.set(k, &b).unwrap();
            assert_eq!(o.0.get(k), Ok(Kept::Bytes(b)));
            o.0.remove(k).unwrap();
            assert_eq!(o.0.get(k), Ok(Kept::Nothing));
        }
        let path = o.0.path(Place::Run).1;
        util::reg_set_text(HKEY_CURRENT_USER, &path, "text", "hello").unwrap();
        reg_set_bytes(HKEY_CURRENT_USER, &path, "short", &[3, 0]).unwrap();
        for k in ["text", "short"] {
            assert_eq!(o.0.get(&Key::new(Place::Run, k)), Ok(Kept::Odd), "{k}");
        }
        let mut all = reg_values(HKEY_CURRENT_USER, &path);
        all.sort();
        assert_eq!(all, ["short", "text"]);
    }
    #[test]
    fn what_is_for_everybody_is_written_by_the_helper_only() {
        let mut o = Own::new("all");
        for p in [Place::AllRun, Place::AllRun32, Place::AllFolder] {
            let k = Key::new(p, "Sound Driver");
            assert!(o.0.set(&k, &[2; 12]).is_err() && o.0.remove(&k).is_err());
        }
        assert!(util::reg_keys(HKEY_CURRENT_USER, &o.0.at).is_empty());
        // And the helper leaves those of the user alone.
        o.0.helps = true;
        for p in [Place::Run, Place::Folder] {
            let k = Key::new(p, "Tide Table");
            assert!(o.0.set(&k, &[2; 12]).is_err() && o.0.remove(&k).is_err());
        }
        for p in [Place::AllRun32, Place::AllFolder] {
            let k = Key::new(p, "Sound Driver");
            o.0.set(&k, &[3; 12]).unwrap();
            assert_eq!(o.0.get(&k), Ok(Kept::Bytes([3; 12])));
            o.0.remove(&k).unwrap();
            assert_eq!(o.0.get(&k), Ok(Kept::Nothing));
        }
    }
    #[test]
    fn the_helper_does_nothing_for_others_orders() {
        let good = format!("run:{}:none:030000000807060504030201", util::sha256(b"nobody has this"));
        for bad in ["", "run", r"HKLM\Software:none:1", &good[1..], &format!("{good},")] {
            assert_eq!(help(bad), SENSELESS, "{bad}");
        }
        // There is no such entry, so that even an administrator who runs the tests changes nothing.
        assert_eq!(help(&good), if helper::elevated() { REFUSED } else { NO_ADMIN });
    }
    #[test]
    fn the_list_of_this_computer_can_be_read() {
        // Looks, and changes nothing.
        let all = list(&Switches::default(), &Undo::default());
        assert!(all.iter().all(|e| !e.name.is_empty() && e.key.is_some() && e.back == core::Back::No));
        let own = all.iter().filter(|e| e.mine()).count();
        assert_eq!(own, keys().len());
        // The helper finds all of those for everybody that are shown.
        let common = common();
        assert!(all.iter().filter(|e| !e.mine()).all(|e| common.iter().filter(|k| e.key.as_ref().is_some_and(|o| k.is(o))).count() == 1));
    }
    #[test]
    fn paths_as_they_are() {
        let notepad = util::system("notepad.exe").to_string_lossy().into_owned();
        assert!(whole("notepad").eq_ignore_ascii_case(&notepad) || whole("notepad").to_lowercase().ends_with(r"\notepad.exe"));
        assert!(!gone(&notepad) && gone(r"C:\Nobody\has\this.exe") && !gone("nobody.exe"));
        assert!(distant(r"\\server\share\a.exe") && !distant(&notepad));
        assert_eq!(whole(r"\\server\SHARE~1\a.exe"), r"\\server\SHARE~1\a.exe");
    }
}
