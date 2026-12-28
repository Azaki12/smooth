//! Updating. The new version is fetched, checked and tried before anything is replaced. The old file
//! stays next to it, and that old program watches over the first seconds of the new one: if it does not
//! start, everything goes back to how it was.
use crate::jobs::{Link, Msg};
use crate::{guard, kept, win};
use smooth_core::i18n::tr;
use smooth_core::release::{self, Memory, Release, Replaced, Version, LARGEST, REPO};
use smooth_platform::util::{sha256, thread};
use smooth_platform::vault::{self, Vault};
use smooth_platform::web;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, DETACHED_PROCESS};

/// What came of looking for a new version.
pub enum Answer {
    Newest(Release),
    /// There is no release, or none this program could use.
    Nothing,
    Silence,
}

fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}
/// The files next to the program that updating needs: the one to come and the one before.
fn new(exe: &Path) -> PathBuf {
    exe.with_extension("new.exe")
}
fn old(exe: &Path) -> PathBuf {
    exe.with_extension("old.exe")
}
/// The version this one has replaced, for those who want it back.
fn before(exe: &Path) -> PathBuf {
    exe.with_extension("before.exe")
}
/// Once nobody needs them any more.
pub fn clean() {
    clean_beside(&exe());
}
/// Smooth is removed, and its guard needs a moment to notice that there is nothing left to guard.
pub fn clean_all_beside(exe: &Path) {
    clean_beside(exe);
    let _ = std::fs::remove_file(before(exe));
    make_room(&guard::other_name(exe), Duration::from_secs(8));
}
fn clean_beside(exe: &Path) {
    let _ = std::fs::remove_file(new(exe));
    if old(exe).exists() && std::fs::rename(old(exe), before(exe)).is_err() {
        let _ = std::fs::remove_file(old(exe));
    }
}

/// Older ones keep their data in plain files, and would not find what is there now.
const READS: Version = Version(0, 6, 1);
fn offered(v: Version, own: Version) -> bool {
    v >= READS && v < own
}
/// Take down the program that is about to be replaced. An update that is taken back leaves the one before that where it is, so
/// that one is remembered too.
fn remember(v: &Vault, exe: &Path) {
    let Ok(b) = std::fs::read(exe) else { return };
    let mut all: Vec<Replaced> = v.load(kept::BEFORE).unwrap_or_default();
    let this = Replaced { version: Version::own().to_string(), sum: sha256(&b) };
    all.retain(|r| *r != this);
    all.insert(0, this);
    all.truncate(2);
    let _ = v.save(kept::BEFORE, &all);
}
/// The version this file is, if it is a program that was replaced here.
fn recognise(v: &Vault, f: &Path) -> Option<Version> {
    let all: Vec<Replaced> = v.load(kept::BEFORE).ok().filter(|a: &Vec<Replaced>| !a.is_empty())?;
    let sum = sha256(&std::fs::read(f).ok()?);
    all.iter().find(|r| r.sum == sum).and_then(|r| Version::parse(&r.version))
}
/// The version somebody can go back to.
pub fn earlier() -> Option<Version> {
    /// The file as it was when it was last looked at, and what it is.
    type Seen = (u64, std::time::SystemTime, Option<Version>);
    static SEEN: std::sync::Mutex<Option<Seen>> = std::sync::Mutex::new(None);
    let f = before(&exe());
    let m = std::fs::metadata(&f).ok()?;
    let at = m.modified().ok()?;
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let known = seen.filter(|s| (s.0, s.1) == (m.len(), at)).map(|s| s.2);
    let v = known.unwrap_or_else(|| recognise(vault::own(), &f));
    *seen = Some((m.len(), at, v));
    v.filter(|v| offered(*v, Version::own()))
}
/// The two change places, or everything stays as it is.
fn swap(exe: &Path) -> std::io::Result<()> {
    let (before, new) = (before(exe), new(exe));
    if !before.exists() {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    let _ = std::fs::remove_file(&new);
    std::fs::rename(exe, &new)?;
    std::fs::rename(&before, exe).inspect_err(|_| drop(std::fs::rename(&new, exe)))?;
    std::fs::rename(&new, &before)
}
/// Go back to it. The copies that are running have to be started again after that.
pub fn go_back() -> Result<(), String> {
    // Looked at again, right before it takes this one's place.
    recognise(vault::own(), &before(&exe())).filter(|v| offered(*v, Version::own())).ok_or(tr("There is no earlier version here"))?;
    kept::keep_ahead(vault::own());
    swap(&exe()).map_err(|e| format!("{} {e}", tr("Smooth cannot change its own file:")))
}

pub fn look(link: &Link) {
    let link = link.clone();
    thread("update", move || {
        let path = format!("repos/{REPO}/releases/latest");
        let text = match web::get(&format!("https://api.github.com/{path}")) {
            Err(e) if web::missing(&e) => Ok(None),
            r => r.map(Some),
        };
        link.send(Msg::Release(match text {
            Ok(t) => t.and_then(|t| release::read(&t)).filter(signed).map_or(Answer::Nothing, Answer::Newest),
            Err(_) => Answer::Silence,
        }));
    });
}

/// Whether it comes from whoever has the key, and not only from whoever has the account on GitHub.
fn signed(r: &Release) -> bool {
    signed_with(release::KEY, r)
}
fn signed_with(key: &str, r: &Release) -> bool {
    let text = release::signed_text(r.version, &r.sum);
    release::unhex(key).zip(release::unhex(&r.signature)).is_some_and(|(k, s)| smooth_platform::sign::verify(&k, &text, &s))
}

/// Fetch it and put it in place. When that has worked, this program only has to end.
pub fn fetch(link: &Link, r: Release, trial: bool) {
    let link = link.clone();
    thread("update", move || {
        let done = bytes(&link, &r).and_then(|b| replace(&exe(), &b, &r, win::shell().map(|s| s.0), trial));
        link.send(Msg::Updated(done));
    });
}
fn bytes(link: &Link, r: &Release) -> Result<Vec<u8>, String> {
    let mut told = 0;
    let part = |n: usize| {
        let p = (n as u64 * 100 / r.size.max(1)).min(100);
        if p >= told + 2 {
            told = p;
            link.send(Msg::Fetched(p as f32 / 100.0));
        }
    };
    let b = web::fetch(&r.url, LARGEST as usize, Duration::from_secs(15 * 60), part).map_err(|e| e.message())?;
    if !signed(r) || b.len() as u64 != r.size || sha256(&b) != r.sum {
        return Err(tr("What arrived is not what was published").into());
    }
    Ok(b)
}

/// `running`: the bar that is to end, so that the new one can take over from it. Without one nothing has to be handed over.
fn replace(exe: &Path, bytes: &[u8], r: &Release, running: Option<u32>, trial: bool) -> Result<(), String> {
    let (new, old) = (new(exe), old(exe));
    let write = || {
        use std::io::Write;
        let mut f = std::fs::File::create(&new)?;
        f.write_all(bytes)?;
        f.sync_all()
    };
    // A folder that belongs to administrators, for example.
    write().map_err(|e| format!("{} {e}", tr("Smooth cannot change its own file:")))?;
    if says(&new).as_deref() != Some(&format!("{} {}", smooth_core::APP, r.version)) {
        let _ = std::fs::remove_file(&new);
        return Err(tr("The new version does not start on this computer").into());
    }
    make_room(&old, Duration::from_secs(30));
    remember(vault::own(), exe);
    // Windows lets a program that is running be renamed, but not overwritten.
    let swapped = std::fs::rename(exe, &old).and_then(|_| std::fs::rename(&new, exe).inspect_err(|_| drop(std::fs::rename(&old, exe))));
    swapped.map_err(|e| format!("{} {e}", tr("Smooth cannot change its own file:")))?;
    let Some(pid) = running else {
        clean_beside(exe);
        return Ok(());
    };
    let mut c = Command::new(&old);
    c.args(["--handover", &pid.to_string(), &r.version.to_string()]).args(trial.then_some("--try"));
    c.creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn().map(drop).map_err(|e| {
        let _ = std::fs::rename(exe, &new);
        let _ = std::fs::rename(&old, exe);
        e.to_string()
    })
}
/// Right after an update the program before it still watches over this one, and Windows keeps the file of whatever is running.
fn make_room(old: &Path, time: Duration) {
    let since = Instant::now();
    while std::fs::remove_file(old).is_err() && old.exists() && since.elapsed() < time {
        std::thread::sleep(Duration::from_millis(200));
    }
}
/// What a program answers to `--version`, if it does so within a moment.
fn says(exe: &Path) -> Option<String> {
    let mut p = Command::new(exe).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn().ok()?;
    // Whoever looks for viruses wants to see a new program first, and may take a while.
    let end = wait(&mut p, Duration::from_secs(20));
    if end.is_none() {
        let _ = p.kill();
    }
    let out = p.wait_with_output().ok()?;
    end.filter(|ok| *ok).map(|_| String::from_utf8_lossy(&out.stdout).trim().to_string())
}
/// `Some(true)`: it has ended well. `None`: it is still running after that time.
fn wait(p: &mut Child, time: Duration) -> Option<bool> {
    let since = Instant::now();
    loop {
        if let Ok(Some(s)) = p.try_wait() {
            return Some(s.success());
        }
        if since.elapsed() > time {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The old program, started under its new name: wait for the running copy to end, start the new one,
/// and take its place again if it ends badly or never gets anywhere.
pub fn hand_over(pid: u32, version: &str, args: &[String]) {
    if !guard::ended(pid, Duration::from_secs(20)) {
        smooth_platform::wins::end(pid);
    }
    let me = exe();
    // smooth.old.exe → smooth.exe
    let exe = me.with_extension("").with_extension("exe");
    if exe == me {
        return;
    }
    let start = || Command::new(&exe).args(args).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn();
    let ok = start().is_ok_and(|mut p| match wait(&mut p, Duration::from_secs(20)) {
        // Somebody may have closed it already.
        Some(ok) => ok,
        None if win::there(win::Role::Shell) => true,
        None => {
            let _ = p.kill();
            false
        }
    });
    if ok {
        return;
    }
    // Its guard may still be busy with the taskbar, so the file can be renamed but not deleted.
    let _ = std::fs::remove_file(new(&exe));
    if std::fs::rename(&exe, new(&exe)).and_then(|_| std::fs::rename(&me, &exe)).is_ok() {
        if let Ok(mut m) = vault::own().load::<Memory>(kept::UPDATE) {
            m.failed = version.into();
            let _ = vault::own().save(kept::UPDATE, &m);
        }
    }
    let _ = start();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_of_the_files() {
        let exe = Path::new(r"C:\Some.folder\smooth.exe");
        assert_eq!(new(exe), Path::new(r"C:\Some.folder\smooth.new.exe"));
        assert_eq!(old(exe).with_extension("").with_extension("exe"), exe);
    }
    #[test]
    fn the_version_before_is_kept_and_can_come_back() {
        let dir = std::env::temp_dir().join(format!("smooth-before-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("smooth.exe");
        let is = |f: &Path| std::fs::read_to_string(f).unwrap_or_default();
        std::fs::write(&exe, "two").unwrap();
        std::fs::write(old(&exe), "one").unwrap();
        std::fs::write(new(&exe), "half of three").unwrap();
        clean_beside(&exe);
        assert_eq!((is(&exe), is(&before(&exe)), old(&exe).exists(), new(&exe).exists()), ("two".into(), "one".into(), false, false));
        // Without a further update there is nothing new to keep.
        clean_beside(&exe);
        assert_eq!(is(&before(&exe)), "one");
        swap(&exe).unwrap();
        assert_eq!((is(&exe), is(&before(&exe)), new(&exe).exists()), ("one".into(), "two".into(), false));
        std::fs::remove_file(before(&exe)).unwrap();
        assert!(swap(&exe).is_err());
        assert_eq!((is(&exe), std::fs::read_dir(&dir).unwrap().count()), ("one".into(), 1), "nothing has happened");
        // The next update keeps the one it replaces.
        std::fs::write(before(&exe), "zero").unwrap();
        std::fs::write(old(&exe), "one").unwrap();
        clean_beside(&exe);
        assert_eq!(is(&before(&exe)), "one");
        clean_all_beside(&exe);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "only the program itself");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn only_a_program_that_was_replaced_is_recognised() {
        let dir = std::env::temp_dir().join(format!("smooth-replaced-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let v = Vault::at(dir.join("new"), dir.join("old"), b"test".to_vec());
        let f = dir.join("smooth.before.exe");
        std::fs::write(&f, "one").unwrap();
        assert_eq!(recognise(&v, &f), None, "nobody knows it");
        remember(&v, &f);
        assert_eq!(recognise(&v, &f), Some(Version::own()));
        std::fs::write(&f, "two").unwrap();
        assert_eq!(recognise(&v, &f), None, "somebody has put another file there");
        remember(&v, &f);
        std::fs::write(&f, "one").unwrap();
        assert_eq!(recognise(&v, &f), Some(Version::own()), "the update after it was taken back");
        assert_eq!(recognise(&v, &dir.join("none.exe")), None);
        v.destroy();
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn only_versions_that_can_read_the_data_are_offered() {
        let own = Version(0, 9, 0);
        for (v, ok) in [(Version(0, 8, 2), true), (Version(0, 6, 1), true), (Version(0, 6, 0), false), (Version(0, 5, 9), false), (Version(0, 9, 0), false), (Version(1, 0, 0), false)] {
            assert_eq!(offered(v, own), ok, "{v}");
        }
    }
    /// Two updates in a row: the second one waits for the watch of the first to end.
    #[test]
    fn waits_for_a_file_in_use() {
        use std::os::windows::fs::OpenOptionsExt;
        let old = std::env::temp_dir().join(format!("smooth-room-{}.exe", std::process::id()));
        std::fs::write(&old, "the one before").unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&old).unwrap();
        make_room(&old, Duration::from_millis(100));
        assert!(old.exists());
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        make_room(&old, Duration::from_secs(20));
        assert!(!old.exists());
        t.join().unwrap();
    }
    #[test]
    fn a_release_without_the_right_signature_is_none() {
        use smooth_platform::sign;
        let hex = |b: &[u8]| b.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let k = sign::new_key().unwrap();
        let (key, sum) = (hex(&sign::public(&k)), sha256(b"the program"));
        let signature = hex(&sign::sign(&k, &release::signed_text(Version(1, 2, 3), &sum)).unwrap());
        let r = Release { version: Version(1, 2, 3), notes: vec![], url: String::new(), api: String::new(), size: 0, sum, signature, page: String::new() };
        assert!(signed_with(&key, &r));
        assert!(!signed(&r), "it was another key");
        assert!(!signed_with(&key, &Release { version: Version(9, 0, 0), ..r.clone() }), "an old one that says it is new");
        assert!(!signed_with(&key, &Release { sum: sha256(b"another program"), ..r.clone() }));
        assert!(!signed_with(&key, &Release { signature: String::new(), ..r }));
    }
    /// Something that is not the program must leave the running one alone.
    #[test]
    fn a_wrong_file_changes_nothing() {
        let dir = std::env::temp_dir().join(format!("smooth-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("smooth.exe");
        std::fs::write(&exe, "the old one").unwrap();
        let r = Release { version: release::Version(9, 9, 9), notes: vec![], url: String::new(), api: String::new(), size: 0, sum: String::new(), signature: String::new(), page: String::new() };
        assert!(replace(&exe, b"not a program", &r, Some(1), false).is_err());
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "the old one");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
