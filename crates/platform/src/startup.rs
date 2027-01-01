//! What starts when somebody signs in, and the switches Task Manager has for it.
//!
//! Nothing here can change or delete an entry, a shortcut or a file. The switches for everybody on this computer are written by programs of Windows.
use crate::util::{reg_drop, reg_set_bytes, reg_text, reg_typed, reg_values};
use crate::{apps, helper, stats, util, wins};
use smooth_core::startup::{self as core, Ask, Change, Entry, Kept, Key, Place, Program, Store, Undo};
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

/// The switches in the registry. Only those of this user can be changed here.
pub struct Switches {
    at: String,
    common: HKEY,
    /// What others have written while the last question was open.
    meanwhile: Vec<(Key, Kept)>,
}
impl Default for Switches {
    fn default() -> Switches {
        Switches { at: core::APPROVED.into(), common: HKEY_LOCAL_MACHINE, meanwhile: vec![] }
    }
}
impl Switches {
    fn path(&self, p: Place) -> (HKEY, String) {
        (if p.mine() { HKEY_CURRENT_USER } else { self.common }, format!(r"{}\{}", self.at, p.switches()))
    }
    fn own(&self, k: &Key) -> std::result::Result<(HKEY, String), String> {
        if k.place.mine() {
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
    /// Windows asks the person, and a program of Windows does it.
    fn ask(&mut self, all: &[Change]) -> Vec<std::result::Result<(), smooth_core::debloat::No>> {
        let from: Vec<Kept> = all.iter().map(|c| c.from).collect();
        let (said, others) = helper::ask(&all.iter().map(core::job).collect::<Vec<_>>(), &from, |i| self.get(&all[i].key).ok());
        self.meanwhile = others.into_iter().map(|(i, k)| (all[i].key.clone(), k)).collect();
        said
    }
    fn meanwhile(&self) -> Vec<(Key, Kept)> {
        self.meanwhile.clone()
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
fn found(p: Place) -> Vec<(Key, Program)> {
    let run = |root, path: &str| {
        let var = |n: &str| std::env::var(n).ok();
        let there = |p: &str| !distant(p) && Path::new(p).is_file();
        let program = |name: &str| core::program(&reg_text(root, path, name)?, var, there).map(whole);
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
                let to = link.then(|| apps::link(&path)).flatten();
                (Key::new(p, &name), to.map_or_else(|| Program::new(&path, ""), |(t, args)| whole(Program::new(&t, &args))))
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
/// A program with its folder, without the eight letters names used to have, and with the file it really is.
fn whole(p: Program) -> Program {
    if distant(&p.path) || !p.sure {
        return p;
    }
    let mut b = [0u16; 1024];
    let mut path = p.path;
    unsafe {
        if !path.contains('\\') {
            let n = SearchPathW(None, &HSTRING::from(&path), w!(".exe"), Some(&mut b), None) as usize;
            if n > 0 && n < b.len() {
                path = util::text(&b[..n]);
            } else if let Some(p) = app_path(&path) {
                path = p;
            }
        }
        if path.contains('~') {
            let n = GetLongPathNameW(&HSTRING::from(&path), Some(&mut b)) as usize;
            if n > 0 && n < b.len() {
                path = util::text(&b[..n]);
            }
        }
    }
    let real = if distant(&path) { None } else { real(&path) };
    Program { real: real.unwrap_or_else(|| path.clone()), path, ..p }
}
/// Where a program says it is that is started by its name alone.
fn app_path(name: &str) -> Option<String> {
    let name = if name.contains('.') { name.to_string() } else { format!("{name}.exe") };
    let at = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{name}");
    let path = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().find_map(|root| reg_text(root, &at, ""))?;
    Some(path.trim().trim_matches('"').replace('/', "\\")).filter(|p| p.contains('\\'))
}
/// The file behind a path on this computer, whatever folders on the way point elsewhere. Programs that run are known by that.
fn real(path: &str) -> Option<String> {
    let mut b = [0u16; 1024];
    let n = unsafe {
        let f = CreateFileW(&HSTRING::from(path), 0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None).ok()?;
        let n = GetFinalPathNameByHandleW(f, &mut b, FILE_NAME_NORMALIZED) as usize;
        let _ = CloseHandle(f);
        n
    };
    let long = (n > 0 && n < b.len()).then(|| util::text(&b[..n]))?;
    Some(match long.strip_prefix(r"\\?\UNC\") {
        Some(far) => format!(r"\\{far}"),
        None => long.strip_prefix(r"\\?\").unwrap_or(&long).to_string(),
    })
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
    let (keys, all): (Vec<Key>, Vec<Program>) = Place::ALL.into_iter().flat_map(found).unzip();
    let names = names(&all.iter().map(|p| p.path.as_str()).collect::<Vec<_>>());
    let together = core::together(&all);
    let running = stats::programs();
    let mut out: Vec<Entry> = vec![];
    for (((key, p), name), shared) in keys.into_iter().zip(all).zip(names).zip(together) {
        let is = s.get(&key).unwrap_or(Kept::Odd);
        let far = distant(&p.path);
        out.push(Entry {
            name: name.unwrap_or_else(|| core::plain(&key).to_string()),
            on: is.on(),
            now: if far || distant(&p.real) { core::Now::Unknown } else { core::now(&p, &running) },
            shared,
            gone: !far && p.sure && gone(&p.path),
            back: undo.at(&key, is),
            far,
            path: p.path,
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
            Own(Switches { at: format!(r"Software\SmoothTest-startup-{name}-{}", std::process::id()), common: HKEY_CURRENT_USER, meanwhile: vec![] })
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
    fn what_is_for_everybody_is_not_written_here() {
        let mut o = Own::new("all");
        for p in [Place::AllRun, Place::AllRun32, Place::AllFolder] {
            let k = Key::new(p, "Sound Driver");
            assert!(o.0.set(&k, &[2; 12]).is_err() && o.0.remove(&k).is_err());
        }
        assert!(util::reg_keys(HKEY_CURRENT_USER, &o.0.at).is_empty());
    }
    #[test]
    fn the_list_of_this_computer_can_be_read() {
        // Looks, and changes nothing.
        let all = list(&Switches::default(), &Undo::default());
        assert!(all.iter().all(|e| !e.name.is_empty() && e.key.is_some() && e.back == core::Back::No));
        let own = all.iter().filter(|e| e.mine()).count();
        assert_eq!(own, keys().len());
        // All of those for everybody that are shown can be switched.
        let common = common();
        assert!(all.iter().filter(|e| !e.mine()).all(|e| common.iter().filter(|k| e.key.as_ref().is_some_and(|o| k.is(o))).count() == 1));
    }
    #[test]
    fn paths_as_they_are() {
        let notepad = util::system("notepad.exe").to_string_lossy().into_owned();
        let whole = |p: &str| super::whole(Program::new(p, ""));
        assert!(whole("notepad").path.eq_ignore_ascii_case(&notepad) || whole("notepad").path.to_lowercase().ends_with(r"\notepad.exe"));
        assert!(!gone(&notepad) && gone(r"C:\Nobody\has\this.exe") && !gone("nobody.exe"));
        assert!(distant(r"\\server\share\a.exe") && !distant(&notepad));
        assert_eq!(whole(r"\\server\SHARE~1\a.exe"), Program::new(r"\\server\SHARE~1\a.exe", ""));
        assert_eq!(whole("nobody has this"), Program::new("nobody has this", ""));
    }
    #[test]
    fn a_folder_that_points_elsewhere_leads_to_the_file() {
        let base = std::env::temp_dir().join(format!("smooth-startup-{}", std::process::id()));
        let (to, link) = (base.join("1.2.3"), base.join("current"));
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(to.join("reef.exe"), "").unwrap();
        let made = std::process::Command::new(util::system("cmd.exe")).args(["/d", "/c", "mklink", "/J"]).args([&link, &to]).output().is_ok_and(|o| o.status.success());
        let p = whole(Program::new(&link.join("reef.exe").to_string_lossy(), ""));
        let real = real(&to.join("reef.exe").to_string_lossy());
        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir_all(&base);
        assert!(made);
        assert!(p.path.ends_with(r"\current\reef.exe") && p.real.ends_with(r"\1.2.3\reef.exe"));
        assert_eq!(Some(p.real), real);
    }
    #[test]
    fn a_program_by_its_name_alone_is_found_where_it_says() {
        assert_eq!(app_path("nobody has this"), None);
        // Whichever this computer has.
        let at = r"Software\Microsoft\Windows\CurrentVersion\App Paths";
        let known: Vec<String> = util::reg_keys(HKEY_LOCAL_MACHINE, at).into_iter().filter(|k| k.to_lowercase().ends_with(".exe")).collect();
        for k in &known {
            if let Some(p) = app_path(k) {
                assert!(p.contains('\\') && !p.contains('"'));
                assert_eq!(app_path(&k[..k.len() - 4]).is_some(), !k[..k.len() - 4].contains('.'));
            }
        }
    }
    /// Which signs Windows takes for the same is in its own tables. What `core` does must never say that two names are one which are two here.
    #[test]
    fn names_are_compared_as_windows_does() {
        use windows::Win32::Globalization::{CompareStringOrdinal, CSTR_EQUAL};
        let same = |a: char, b: char| {
            let w = |c: char| c.encode_utf16(&mut [0; 2]).to_vec();
            unsafe { CompareStringOrdinal(&w(a), &w(b), true) == CSTR_EQUAL }
        };
        let mut wrong = vec![];
        for a in (1..0x20000).filter_map(char::from_u32) {
            for b in a.to_uppercase().chain(a.to_lowercase()).filter(|b| *b != a) {
                let here = Key::new(Place::Run, &a.to_string()).is(&Key::new(Place::Run, &b.to_string()));
                wrong.extend((here && !same(a, b)).then_some((a, b)));
            }
        }
        assert_eq!(wrong, []);
    }
}
