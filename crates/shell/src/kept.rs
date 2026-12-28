//! What is kept from one run to the next. The labels are those of the plain files versions before 0.7 had.
use smooth_core::config::Config;
use smooth_platform::vault::{self, Vault};
use smooth_platform::{icons, taskbar};
use std::io::Result;

pub const SETTINGS: &str = "config.toml";
pub const TODOS: &str = "todos.json";
pub const EVENTS: &str = "events.json";
pub const STASH: &str = "stash.json";
pub const SCREEN: &str = "screen.json";
pub const UPDATE: &str = "update.json";
/// Which program was replaced by an update, and what its file has to look like.
pub const BEFORE: &str = "before.json";
/// There only while one runs, for the next copy.
pub const TIMER: &str = "timer.json";
/// The last limits Claude Code reported.
pub const CLAUDE: &str = "claude.json";
/// The status line of Claude Code before Smooth, and all its settings.
pub const CLAUDE_LINE: &str = "claude-line.txt";
pub const CLAUDE_BEFORE: &str = "claude-before";
/// The last copies of the calendars, by address.
pub const FEEDS: &str = "feeds";
pub const CRASH: &str = "crash.txt";
/// How the window to manage it from was left, and the small widget.
pub const MANAGER: &str = "manager.json";
pub const WIDGET: &str = "widget.json";

/// What somebody would miss. The rest can be fetched again or is of no use to anybody.
pub const MISSED: [&str; 8] = [SETTINGS, TODOS, EVENTS, STASH, SCREEN, UPDATE, CLAUDE_LINE, taskbar::NOTE];

/// Something somebody may want to be rid of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Clips,
    /// To-dos, and events added here.
    Lists,
    Screen,
    /// All of these and the settings.
    All,
}
impl Kind {
    pub fn has(self, k: Kind) -> bool {
        self == k || self == Kind::All
    }
    pub fn labels(self) -> &'static [&'static str] {
        match self {
            Kind::Clips => &[STASH],
            Kind::Lists => &[TODOS, EVENTS],
            Kind::Screen => &[SCREEN],
            Kind::All => &[SETTINGS, TODOS, EVENTS, STASH, SCREEN, CLAUDE, FEEDS, TIMER, CRASH, MANAGER, WIDGET, icons::NOTE],
        }
    }
}
/// Remove it from the disk, also what was set aside.
pub fn clear(v: &Vault, k: Kind) {
    for l in k.labels() {
        v.remove(l);
        v.forget_aside(l);
    }
    if k.has(Kind::Clips) {
        v.sweep(crate::pictures::FOLDER, &[], std::time::SystemTime::now() + std::time::Duration::from_secs(60));
    }
}

pub fn settings() -> Result<Config> {
    settings_in(vault::own())
}
fn settings_in(v: &Vault) -> Result<Config> {
    let Some(t) = v.text(SETTINGS)? else { return Ok(Config::default()) };
    if !Config::understood(&t) {
        v.set_aside(SETTINGS);
    }
    Ok(Config::parse(&t))
}
/// The bar, the manager and the small widget all change the settings, each with a copy of its own. This is what they were when this
/// copy last saw them on the disk, so nobody undoes what another one has done.
#[derive(Default)]
pub struct Ledger {
    base: Config,
}
impl Ledger {
    pub fn new(base: Config) -> Ledger {
        Ledger { base }
    }
    /// Write down what has changed here. Gives back all of it, together with what others have changed, and whether anything was new.
    pub fn push(&mut self, v: &Vault, mine: &Config) -> Result<(Config, bool)> {
        v.turn(|| {
            let theirs = settings_in(v)?;
            let all = Config::merge(&self.base, mine, &theirs);
            let new = all != theirs;
            if new {
                v.write(SETTINGS, all.text().as_bytes())?;
            }
            self.base.clone_from(&all);
            Ok((all, new))
        })
    }
    /// Somebody else has changed them.
    pub fn pull(&mut self, v: &Vault, mine: &Config) -> Result<Config> {
        let theirs = settings_in(v)?;
        let base = std::mem::replace(&mut self.base, theirs);
        Ok(Config::merge(&base, mine, &self.base))
    }
}
pub fn save_settings(c: &Config) -> Result<()> {
    vault::own().write(SETTINGS, c.text().as_bytes())
}
/// Smooth is removed and the rest stays: what nobody would miss goes.
pub fn forget() {
    for l in [CLAUDE, CRASH, UPDATE, TIMER, FEEDS, CLAUDE_LINE, CLAUDE_BEFORE, MANAGER, WIDGET, BEFORE] {
        vault::own().remove(l);
    }
}
/// A program that is ending badly writes down why. Whatever it was doing may hold on to what is needed for that, so it does not
/// wait for long.
pub fn crashed(text: String) {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().spawn(move || {
        let _ = vault::own().write(CRASH, text.as_bytes());
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn vault(name: &str) -> Vault {
        let dir = std::env::temp_dir().join(format!("smooth-kept-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Vault::at(dir.join("new"), dir.join("old"), b"test".to_vec())
    }
    #[test]
    fn clearing_removes_what_was_named_and_nothing_else() {
        let v = vault("clear");
        let picture = crate::pictures::label("one");
        let all = [SETTINGS, TODOS, EVENTS, STASH, SCREEN, CLAUDE, CRASH, UPDATE, CLAUDE_LINE, taskbar::NOTE, picture.as_str()];
        for (k, gone) in
            [(Kind::Clips, &[STASH, &picture][..]), (Kind::Lists, &[TODOS, EVENTS]), (Kind::Screen, &[SCREEN]), (Kind::All, &[SETTINGS, TODOS, EVENTS, STASH, SCREEN, CLAUDE, CRASH, &picture])]
        {
            for l in all {
                v.write(l, b"{}").unwrap();
                v.set_aside(l);
            }
            clear(&v, k);
            for l in all {
                assert_eq!(v.exists(l), !gone.contains(&l), "{k:?}: {l}");
            }
        }
        // Whatever an earlier look could not read is not in the way of a new beginning.
        assert!(v.write(TODOS, b"[]").is_ok());
        v.destroy();
    }
    #[test]
    fn two_programs_take_turns_with_the_settings() {
        let v = vault("turns");
        let (mut a, mut b) = (Ledger::default(), Ledger::default());
        let (mut bar, mut manager) = (Config::default(), Config::default());
        bar.bar.magnify = false;
        assert!(a.push(&v, &bar).unwrap().1);
        manager.home.focus_minutes = 45;
        // It knows nothing yet of what the bar has done.
        let (now, written) = b.push(&v, &manager).unwrap();
        assert!(written && !now.bar.magnify && now.home.focus_minutes == 45);
        bar = a.pull(&v, &bar).unwrap();
        assert_eq!(bar, now);
        assert!(!a.push(&v, &bar).unwrap().1, "nothing is new, so nothing is written and nobody is told");
        // Something not saved yet survives reading.
        bar.look.tint = 0.4;
        manager = now;
        manager.bar.magnify = true;
        b.push(&v, &manager).unwrap();
        bar = a.pull(&v, &bar).unwrap();
        assert!(bar.bar.magnify && bar.look.tint == 0.4);
        assert_eq!(a.push(&v, &bar).unwrap().0, bar);
        assert_eq!(b.pull(&v, &manager).unwrap(), bar);
        v.destroy();
    }
}
