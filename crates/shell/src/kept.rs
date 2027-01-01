//! What is kept from one run to the next. The labels are those of the plain files versions before 0.7 had.
use smooth_core::config::Config;
use smooth_core::release::Version;
use smooth_core::stash::Stash;
use smooth_core::stickies::Stickies;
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
/// All settings, from before somebody went back to an older version that may not know all of them.
pub const AHEAD: &str = "ahead";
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
/// How the window to manage it from was left, the small widget, the floating clock, the floating clipboard, the sticky notes, and the floating battery.
pub const MANAGER: &str = "manager.json";
pub const WIDGET: &str = "widget.json";
pub const CLOCK: &str = "clock.json";
pub const BOARD: &str = "board.json";
pub const NOTES: &str = "notes.json";
pub const BATTERY: &str = "battery.json";
/// How the switches of other programs that start with Windows were before they were changed here. Like the next one it stays when Smooth is
/// removed and the rest stays: whoever installs it again can still put them back.
pub const STARTUP: &str = "startup";
/// How the settings of Windows were that were changed on the page for that. Not one of the things that can be cleared: there would be no way back.
pub const DEBLOAT: &str = "debloat";
/// The sticky notes themselves.
pub const STICKIES: &str = "stickies.json";
/// Where each of those is that has a window of its own, and the pictures on them.
const SLIPS: &str = "slips";
pub const NOTE_PICTURES: &str = "note pictures";
pub fn slip(id: u32) -> String {
    format!("{SLIPS}/{id}")
}
/// The notes on the disk; `None` if there is something nobody can make sense of. That is set aside.
pub fn stickies(v: &Vault) -> Result<Option<Stickies>> {
    let Some(t) = v.text(STICKIES)? else { return Ok(None) };
    let read = serde_json::from_str::<Stickies>(&t).ok().map(|mut s| {
        s.repair();
        s
    });
    if read.is_none() {
        v.set_aside(STICKIES);
    }
    Ok(read)
}
/// Forget where notes were that are no more, and their pictures. Somebody may want back what they have just thrown away.
pub fn tidy_notes(v: &Vault, all: &Stickies) {
    let labels: Vec<_> = all.all.iter().filter(|s| s.out).map(|s| slip(s.id)).collect();
    let pictures: Vec<_> = all.pictures().iter().map(|p| format!("{NOTE_PICTURES}/{p}")).collect();
    let day = std::time::SystemTime::now() - std::time::Duration::from_secs(86_400);
    v.sweep(SLIPS, &labels, day);
    v.sweep(NOTE_PICTURES, &pictures, day);
}

/// What somebody would miss. The rest can be fetched again or is of no use to anybody.
pub const MISSED: [&str; 9] = [SETTINGS, TODOS, EVENTS, STICKIES, STASH, SCREEN, UPDATE, CLAUDE_LINE, taskbar::NOTE];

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
            Kind::All => &[SETTINGS, AHEAD, TODOS, EVENTS, STICKIES, STASH, SCREEN, CLAUDE, FEEDS, TIMER, CRASH, MANAGER, WIDGET, CLOCK, BOARD, NOTES, STARTUP, icons::NOTE],
        }
    }
}
/// Remove it from the disk, also what was set aside.
pub fn clear(v: &Vault, k: Kind) {
    // Snippets were written, and not copied, so they are no part of what was.
    let mut stash = if k == Kind::Clips { v.load::<Stash>(STASH).unwrap_or_default() } else { Stash::default() };
    stash.only_snippets();
    for l in k.labels() {
        // A file with notes that is missing is an accident to every program that has them, and is written again. Not this one.
        if *l != STICKIES || v.save(l, &Stickies::default()).is_err() {
            v.remove(l);
        }
        v.forget_aside(l);
    }
    if !stash.items.is_empty() {
        let _ = v.save(STASH, &stash);
    }
    let soon = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    if k == Kind::All {
        v.sweep(SLIPS, &[], soon);
        v.sweep(NOTE_PICTURES, &[], soon);
    }
    if k.has(Kind::Clips) {
        let looks: Vec<_> = stash.kept().map(crate::pictures::label).collect();
        v.sweep(crate::pictures::FOLDER, &looks, soon);
        crate::pictures::take_back(v);
    }
}

pub fn settings() -> Result<Config> {
    settings_in(vault::own())
}
/// The same when a program starts, together with what an older version has left out in the meantime.
pub fn settings_at_start() -> Result<Config> {
    let v = vault::own();
    if v.exists(AHEAD) {
        v.turn(|| back_again(v, Version::own()));
    }
    settings_in(v)
}
fn back_again(v: &Vault, own: Version) {
    let Ok((by, kept)) = v.load::<(String, String)>(AHEAD) else { return };
    if Version::parse(&by).is_some_and(|by| by > own) {
        // This is the older one.
        return;
    }
    match v.text(SETTINGS) {
        Ok(Some(now)) => match Config::regain(&now, &kept) {
            // The copy stays until the next start: this version may still be taken back.
            Some(c) => drop(v.write(SETTINGS, c.text().as_bytes())),
            None => v.remove(AHEAD),
        },
        Ok(None) => v.remove(AHEAD),
        Err(_) => {}
    }
}
/// Before an older version takes over.
pub fn keep_ahead(v: &Vault) {
    if let Ok(Some(t)) = v.text(SETTINGS) {
        let _ = v.save(AHEAD, &(Version::own().to_string(), t));
    }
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
const LEFTOVERS: [&str; 14] = [CLAUDE, CRASH, UPDATE, TIMER, FEEDS, CLAUDE_LINE, CLAUDE_BEFORE, MANAGER, WIDGET, CLOCK, BOARD, NOTES, BEFORE, AHEAD];
/// Smooth is removed and the rest stays: what nobody would miss goes.
pub fn forget() {
    for l in LEFTOVERS {
        vault::own().remove(l);
    }
    crate::pictures::take_back(vault::own());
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
    fn an_older_version_in_between_takes_nothing_away() {
        let v = vault("ahead");
        let mut c = Config::default();
        c.profiles.add(&c.bar, "Everyday", "Work");
        v.write(SETTINGS, c.text().as_bytes()).unwrap();
        keep_ahead(&v);
        let own = Version::own();
        // The older one does not know profiles, and writes the settings without them.
        let text = c.text();
        v.write(SETTINGS, &text.as_bytes()[..text.find("[profiles]").unwrap()]).unwrap();
        back_again(&v, Version(0, 0, 1));
        assert!(settings_in(&v).unwrap().profiles.list.is_empty() && v.exists(AHEAD), "that is the older one");
        back_again(&v, own);
        assert_eq!(settings_in(&v).unwrap(), c);
        back_again(&v, own);
        assert!(!v.exists(AHEAD), "it is not needed any more");
        back_again(&v, own);
        assert_eq!(settings_in(&v).unwrap(), c);
        keep_ahead(&v);
        clear(&v, Kind::All);
        assert!(!v.exists(AHEAD));
    }
    #[test]
    fn what_was_changed_in_windows_can_still_be_put_back_later() {
        assert!(![STARTUP, DEBLOAT].iter().any(|l| LEFTOVERS.contains(l)));
        assert!(!Kind::All.labels().contains(&DEBLOAT));
    }
    #[test]
    fn a_snippet_that_stays_keeps_its_looks() {
        let v = vault("looks");
        let looks = |t: &str| crate::sheet::keep(&v, &smooth_core::rich::Rich::read(t, |_| None).unwrap()).unwrap();
        let (mine, copied) = (looks("<b>mine</b>"), looks("<i>copied</i>"));
        let mut s = Stash::default();
        s.push(smooth_core::stash::StashKind::Text("copied".into()), 1, None);
        s.dress(s.items[0].id, &copied);
        let id = s.write(0, "Mine", "mine", 2);
        s.dress(id, &mine);
        v.save(STASH, &s).unwrap();
        clear(&v, Kind::Clips);
        assert_eq!(v.load::<Stash>(STASH).unwrap().items.len(), 1);
        assert!(crate::sheet::load(&v, &mine).is_some() && crate::sheet::load(&v, &copied).is_none());
        clear(&v, Kind::All);
        assert!(crate::sheet::load(&v, &mine).is_none());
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
            let lent = [crate::win::Role::Shell, crate::win::Role::Board, crate::win::Role::Notes].map(|r| crate::pictures::lent_by(&v, r));
            lent.iter().for_each(|d| std::fs::create_dir_all(d.join("x")).unwrap());
            clear(&v, k);
            for d in lent {
                assert_eq!(d.exists(), !k.has(Kind::Clips), "nor does a copy for another program stay");
                let _ = std::fs::remove_dir_all(d);
            }
            for l in all {
                assert_eq!(v.exists(l), !gone.contains(&l), "{k:?}: {l}");
            }
        }
        // Those who still have the notes write them again if their file is only gone, but not after this.
        assert_eq!(stickies(&v).unwrap(), Some(Stickies::default()));
        v.remove(STICKIES);
        assert_eq!(stickies(&v).unwrap(), None);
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
