//! Looking after Smooth from outside, also while it is not running: start and stop it, keep a copy of the settings, forget lists.
use crate::guard;
use crate::kept::{self, Kind};
use crate::win::{self, Call, Role};
use smooth_core::config::Config;
use smooth_core::date::Date;
use smooth_core::i18n::tr;
use smooth_core::stash::Stash;
use smooth_core::store::{self, OwnEvent, ScreenTime, Todo};
use smooth_platform::vault::{self, Vault};
use smooth_platform::{taskbar, wins};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

type Done = Result<(), String>;

/// What Smooth remembers, in numbers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Things {
    pub clips: usize,
    pub pictures: usize,
    pub todos: usize,
    pub events: usize,
    /// The first day of the screen time.
    pub since: Option<Date>,
    /// When it last ended by itself, in seconds since 1970, and the report about it.
    pub crash: Option<(i64, String)>,
}
pub fn things(v: &Vault) -> Things {
    let stash: Stash = v.load(kept::STASH).unwrap_or_default();
    let pictures = stash.items.iter().filter(|i| i.is_image()).count();
    let screen: ScreenTime = v.load(kept::SCREEN).unwrap_or_default();
    Things {
        clips: stash.items.len() - pictures,
        pictures,
        todos: v.load::<Vec<Todo>>(kept::TODOS).unwrap_or_default().len(),
        events: v.load::<Vec<OwnEvent>>(kept::EVENTS).unwrap_or_default().len(),
        since: screen.days.keys().next().and_then(|k| Date::parse(k)),
        crash: v.text(kept::CRASH).ok().flatten().map(|t| (v.written(kept::CRASH).unwrap_or(0), t)),
    }
}

/// Start another copy of this program.
pub fn spawn(args: &[impl AsRef<std::ffi::OsStr>]) -> Done {
    std::env::current_exe().and_then(|exe| Command::new(exe).args(args).spawn()).map(drop).map_err(|e| e.to_string())
}
/// Wait until the bar can be spoken to.
fn up() -> Done {
    for _ in 0..200 {
        if win::shell().is_some() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(tr("Smooth did not start").into())
}
pub fn start(trial: bool) -> Done {
    if win::shell().is_none() {
        spawn(if trial { &["--try"] } else { &[] })?;
    }
    up()
}
/// Beside the taskbar, whatever it does now.
pub fn trial() -> Done {
    if win::shell().is_some_and(|s| s.1) {
        return Ok(());
    }
    stop()?;
    start(true)
}
/// To the version before. Whatever comes of that, it runs again afterwards if it did.
pub fn go_back() -> Done {
    let was = win::shell();
    stop()?;
    let done = crate::update::go_back();
    let again = was.map_or(Ok(()), |s| start(s.1));
    done.and(again)
}
/// Ask the bar to end, and wait until it has.
pub fn stop() -> Done {
    match win::call(Role::Shell, Call::Quit) {
        Some(pid) if guard::ended(pid, Duration::from_secs(10)) => Ok(()),
        // It has more rights than this program, and does not listen to it.
        None if win::shell().is_none() => Ok(()),
        _ => still_there(),
    }
}
fn still_there() -> Done {
    Err(tr("Smooth is still running").into())
}
/// It does not react any more. Its guard gives the taskbar back.
fn end_hanging(pid: u32) -> Done {
    wins::end(pid);
    if guard::ended(pid, Duration::from_secs(3)) {
        Ok(())
    } else {
        still_there()
    }
}
/// Whatever state things are in: the taskbar of Windows is there afterwards, and Smooth is not in the way.
pub fn taskbar_back() -> Done {
    let there = win::shell();
    let asked = win::call(Role::Shell, Call::Quit);
    let ended = match asked.or(there.map(|s| s.0)) {
        Some(pid) if asked.is_none() || !guard::ended(pid, Duration::from_secs(5)) => end_hanging(pid),
        _ => Ok(()),
    };
    taskbar::restore_anyway();
    ended
}
/// Smooth ends and comes back, and a timer goes on. One that is not running only starts.
pub fn restart() -> Done {
    let Some((there, trial)) = win::shell() else { return start(false) };
    match win::call(Role::Shell, Call::Restart) {
        Some(pid) if guard::ended(pid, Duration::from_secs(10)) => up(),
        asked => {
            end_hanging(asked.unwrap_or(there))?;
            start(trial)
        }
    }
}

/// The settings as a file of the user, which anybody can read.
pub fn backup(path: &Path, c: &Config) -> Done {
    std::fs::write(path, c.text()).map_err(|e| e.to_string())
}
/// Whether a copy of them could tell others what is only for this user: whoever has the address of a calendar can read it.
pub fn private(c: &Config) -> bool {
    !c.feeds.calendars.is_empty() || c.ai.sources.iter().any(|s| s.starts_with("https://"))
}
/// Such a file, or why it is none. What it does not speak of stays as it is `now`. Also the names of what could not be read.
pub fn restore(path: &Path, now: &Config) -> Result<(Config, Vec<String>), String> {
    let wrong = || tr("This is not a file with settings of Smooth").to_string();
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > 1 << 20 {
        return Err(wrong());
    }
    let text = store::text(&std::fs::read(path).map_err(|e| e.to_string())?);
    Config::recognised(&text).then(|| Config::read(&text, now)).ok_or_else(wrong)
}
/// The running copy has them in memory and forgets them itself.
pub fn clear(k: Kind) -> Done {
    let call = match k {
        Kind::Clips => Call::ClearClips,
        Kind::Lists => Call::ClearLists,
        Kind::Screen => Call::ClearScreen,
        Kind::All => Call::ClearAll,
    };
    let answer = win::ask(Role::Shell, call, Duration::from_secs(10));
    // One that hangs would write its lists again when it wakes up.
    let hanging = match answer {
        win::Answer::Silence(pid) => {
            let trial = win::shell().is_some_and(|s| s.1);
            end_hanging(pid)?;
            Some(trial)
        }
        _ => None,
    };
    if answer != win::Answer::Done {
        let v = vault::own();
        if k == Kind::All && kept::settings().is_ok_and(|c| c.ai.claude) {
            let _ = crate::install::claude_undo();
        }
        kept::clear(v, k);
    }
    hanging.map_or(Ok(()), start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::stash::StashKind;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("smooth-deeds-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    #[test]
    fn a_copy_of_the_settings_brings_all_of_them_back() {
        let dir = folder("backup");
        let file = dir.join("mine.toml");
        let mut c = Config::default();
        c.general.name = "Zażółć 😀".into();
        c.games.exes = vec![r"C:\Games\one.exe".into()];
        c.look.tint = 0.4;
        backup(&file, &c).unwrap();
        let back = || restore(&file, &Config::default()).unwrap();
        assert_eq!(back(), (c.clone(), vec![]));
        // A file that has been through an editor that marks its files.
        let text = std::fs::read(&file).unwrap();
        std::fs::write(&file, [&[0xEF, 0xBB, 0xBF][..], &text].concat()).unwrap();
        assert_eq!(back(), (c.clone(), vec![]));
        std::fs::write(&file, "[look]\ntheme = \"sepia\"\ntint = 0.7").unwrap();
        let (part, lost) = restore(&file, &c).unwrap();
        assert_eq!((part.general.name, part.look.tint, lost), (c.general.name, 0.7, vec!["look.theme".to_string()]));
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn what_is_not_a_settings_file_is_refused() {
        let dir = folder("wrong");
        let file = dir.join("some.toml");
        for text in ["", "   \n", "hello", "{\"a\": 1}", "[package]\nname = \"x\"", "\u{0}\u{1}\u{2}"] {
            std::fs::write(&file, text).unwrap();
            assert!(restore(&file, &Config::default()).is_err(), "{text:?}");
        }
        std::fs::write(&file, vec![b'#'; 3 << 20]).unwrap();
        assert!(restore(&file, &Config::default()).is_err(), "far too long");
        assert!(restore(&dir.join("none.toml"), &Config::default()).is_err());
        assert!(restore(&dir, &Config::default()).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn a_copy_with_private_addresses_is_known() {
        let mut c = Config::default();
        c.ai.sources = vec![r"C:\limits.json".into()];
        assert!(!private(&c));
        c.feeds.calendars = vec!["https://calendar.example/private-1/basic.ics".into()];
        assert!(private(&c));
    }
    #[test]
    fn counts_what_is_kept() {
        let dir = folder("things");
        let v = Vault::at(dir.join("new"), dir.join("old"), b"test".to_vec());
        assert_eq!(things(&v), Things::default());
        let day = Date::new(2026, 12, 1);
        let mut stash = Stash::default();
        stash.push(StashKind::Text("a".into()), 1, None);
        stash.push(StashKind::Text("b".into()), 2, None);
        stash.push(StashKind::Image("c.png".into()), 3, None);
        v.save(kept::STASH, &stash).unwrap();
        v.save(kept::TODOS, &vec![Todo { text: "x".into(), done: false, day }]).unwrap();
        v.save(kept::EVENTS, &vec![OwnEvent { title: "y".into(), start: 5, midnight: false }; 2]).unwrap();
        let mut s = ScreenTime::default();
        s.add(day, "app", 60);
        s.add(day.add(3), "app", 60);
        v.save(kept::SCREEN, &s).unwrap();
        v.write(kept::CRASH, b"Smooth 1\nboom").unwrap();
        let t = things(&v);
        assert_eq!((t.clips, t.pictures, t.todos, t.events, t.since), (2, 1, 1, 2, Some(day)));
        assert_eq!(t.crash.as_ref().map(|c| c.1.as_str()), Some("Smooth 1\nboom"));
        kept::clear(&v, Kind::All);
        assert_eq!(things(&v), Things::default());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn what_cannot_be_undone_asks_first() {
        use crate::state::Deed::*;
        for d in [Reset, Restore, GoBack, Clear(Kind::Clips), Clear(Kind::Lists), Clear(Kind::Screen), Clear(Kind::All)] {
            assert!(d.asks(), "{d:?}");
        }
        for d in [Start, Trial, Stop, Restart, TaskbarBack, Backup, CopyReport, Widget(true), Widget(false), AddGame] {
            assert!(!d.asks(), "{d:?}");
        }
    }
}
