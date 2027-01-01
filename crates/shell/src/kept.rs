//! What is kept from one run to the next. The labels are those of the plain files versions before 0.7 had.
use smooth_core::config::Config;
use smooth_core::release::Version;
use smooth_core::stash::Stash;
use smooth_core::stickies::Stickies;
use smooth_platform::vault::{self, Vault};
use smooth_platform::{icons, taskbar};
use std::io::Result;

pub const SETTINGS: &str = "config.toml";
/// The same once more, should that one be damaged. Whoever removes the settings on purpose removes this one first: settings that are missing while it is
/// there are an accident.
pub const SPARE: &str = "settings again";
/// There only until somebody has been told of such an accident.
const MENDED: &str = "mended";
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
            Kind::All => &[SPARE, SETTINGS, MENDED, AHEAD, TODOS, EVENTS, STICKIES, STASH, SCREEN, CLAUDE, FEEDS, TIMER, CRASH, MANAGER, WIDGET, CLOCK, BOARD, NOTES, STARTUP, icons::NOTE],
        }
    }
}
/// Remove it from the disk, also what was set aside.
pub fn clear(v: &Vault, k: Kind) {
    v.turn(|| clear_now(v, k));
}
fn clear_now(v: &Vault, k: Kind) {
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
    if v.exists(AHEAD) && settings_in(v).is_ok() {
        v.turn(|| back_again(v, Version::own()));
    }
    let now = settings_in(v)?;
    v.turn(|| {
        // A version before 0.17 does not write it.
        if let (Ok(Some(t)), Ok(spare)) = (v.text(SETTINGS), v.text(SPARE)) {
            if Config::understood(&t) && spare.as_ref() != Some(&t) {
                write_spare(v, &t);
            }
        }
    });
    Ok(now)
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
    settings_or(v, None)
}
/// `known`: what they were when this program last saw them.
fn settings_or(v: &Vault, known: Option<&Config>) -> Result<Config> {
    // Reading sets aside what is damaged, and that must not be what another program has just put in its place.
    v.turn(|| {
        let was = v.written(SETTINGS).or(v.aside_written(SETTINGS));
        match v.text(SETTINGS)? {
            Some(t) if Config::understood(&t) => return Ok(Config::parse(&t)),
            Some(_) => v.set_aside(SETTINGS),
            None if !v.exists(SPARE) && v.aside_written(SETTINGS).is_none() => return Ok(Config::default()),
            None => {}
        }
        mend(v, known, was)
    })
}
/// The settings were there and make no sense, or they are gone and nobody has removed them. `was`: when they were written.
fn mend(v: &Vault, known: Option<&Config>, was: Option<i64>) -> Result<Config> {
    let copied = v.written(SPARE);
    let spare = v.text(SPARE)?.filter(|t| Config::understood(t)).map(|t| Config::parse(&t));
    // Both are always written one after the other, but an older version only knows the one. Something may have been switched off since.
    let old = was.zip(copied).is_some_and(|(was, copied)| was > copied + 10);
    let (now, how) = match (spare, known) {
        (Some(c), None) if old => (c.careful(), Mended::Old),
        (_, Some(c)) if old => (c.clone(), Mended::Copy),
        (Some(c), _) => (c, Mended::Copy),
        (None, Some(c)) => (c.clone(), Mended::Copy),
        (None, None) => {
            let mut c = Config::default().careful();
            // It is not a first start.
            c.general.welcomed = true;
            (c, Mended::New)
        }
    };
    // If that does not work, the next one tries again.
    if write_settings(v, &now.text()).is_ok() {
        let _ = v.write(MENDED, &[how as u8]);
    }
    Ok(now)
}
/// What is used instead of settings that were damaged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mended {
    /// The copy, as it was written with them.
    Copy,
    /// A copy from before the last change.
    Old,
    New,
}
/// Whether that has happened. Only the first one who asks is told.
pub fn mended(v: &Vault) -> Option<Mended> {
    if !v.exists(MENDED) {
        return None;
    }
    v.turn(|| {
        let how = v.read(MENDED).ok().flatten();
        v.remove(MENDED);
        how.and_then(|h| [Mended::Copy, Mended::Old, Mended::New].into_iter().find(|m| h == [*m as u8]))
    })
}
fn write_spare(v: &Vault, text: &str) {
    if v.write(SPARE, text.as_bytes()).is_err() {
        // One that is older than the settings would bring back what was switched off.
        v.remove(SPARE);
    }
}
fn write_settings(v: &Vault, text: &str) -> Result<()> {
    write_spare(v, text);
    v.write(SETTINGS, text.as_bytes())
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
            let theirs = settings_or(v, Some(&self.base))?;
            let all = Config::merge(&self.base, mine, &theirs);
            let new = all != theirs;
            if new {
                write_settings(v, &all.text())?;
            }
            self.base.clone_from(&all);
            Ok((all, new))
        })
    }
    /// Somebody else has changed them.
    pub fn pull(&mut self, v: &Vault, mine: &Config) -> Result<Config> {
        let theirs = settings_or(v, Some(&self.base))?;
        let base = std::mem::replace(&mut self.base, theirs);
        Ok(Config::merge(&base, mine, &self.base))
    }
}
pub fn save_settings(c: &Config) -> Result<()> {
    save_in(vault::own(), c)
}
fn save_in(v: &Vault, c: &Config) -> Result<()> {
    v.turn(|| {
        write_settings(v, &c.text())?;
        v.remove(MENDED);
        Ok(())
    })
}
const LEFTOVERS: [&str; 16] = [SPARE, MENDED, CLAUDE, CRASH, UPDATE, TIMER, FEEDS, CLAUDE_LINE, CLAUDE_BEFORE, MANAGER, WIDGET, CLOCK, BOARD, NOTES, BEFORE, AHEAD];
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
        vault_again(name)
    }
    /// The same, as another program sees it.
    fn vault_again(name: &str) -> Vault {
        let dir = std::env::temp_dir().join(format!("smooth-kept-{name}-{}", std::process::id()));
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
        let looks = |t: &str| crate::sheet::keep(&v, &smooth_core::rich::Rich::read(t, |_| None).unwrap()).unwrap().0;
        let (mine, copied) = (looks("<b>mine</b>"), looks("<i>copied</i>"));
        let mut s = Stash::default();
        s.push(smooth_core::stash::StashKind::Text("copied".into()), 1, None);
        s.dress(s.items[0].id, &copied, 9);
        let id = s.write(0, "Mine", "mine", 2);
        s.dress(id, &mine, 9);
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
    /// What nobody can open, as a power cut leaves it: with the time it was written at, or `later`.
    fn damage(v: &Vault, label: &str, later: u64) {
        let (path, was) = (v.place_of(label), v.stamps(&[label])[0].unwrap());
        std::fs::write(&path, [7; 90]).unwrap();
        let f = std::fs::File::options().write(true).open(&path).unwrap();
        f.set_modified(was + std::time::Duration::from_secs(later)).unwrap();
    }
    fn chosen() -> Config {
        let mut c = Config::default().careful();
        c.look.tint = 0.4;
        c.general.welcomed = true;
        c
    }
    #[test]
    fn damaged_settings_come_back_from_their_copy() {
        for gone in [false, true] {
            let v = vault(if gone { "gone" } else { "damaged" });
            assert_eq!((settings_in(&v).unwrap(), mended(&v)), (Config::default(), None), "a first start is no accident");
            Ledger::default().push(&v, &chosen()).unwrap();
            if gone {
                std::fs::remove_file(v.place_of(SETTINGS)).unwrap();
            } else {
                damage(&v, SETTINGS, 0);
            }
            assert_eq!(settings_in(&v).unwrap(), chosen());
            assert_eq!(settings_in(&v).unwrap(), chosen(), "and the next one finds them in their place");
            assert_eq!((mended(&v), mended(&v)), (Some(Mended::Copy), None), "said once");
            // The other way round nobody notices anything.
            damage(&v, SPARE, 0);
            assert_eq!((settings_in(&v).unwrap(), mended(&v)), (chosen(), None));
            v.destroy();
        }
        // Something that can be opened and is no text of settings.
        let v = vault("nonsense");
        save_in(&v, &chosen()).unwrap();
        v.write(SETTINGS, b"[look\ntint").unwrap();
        assert_eq!((settings_in(&v).unwrap(), mended(&v)), (chosen(), Some(Mended::Copy)));
        v.destroy();
    }
    #[test]
    fn without_a_good_copy_nothing_is_kept_or_fetched() {
        let careful = |c: &Config| !c.feeds.clipboard && !c.general.updates && c.general.welcomed;
        let v = vault("both");
        save_in(&v, &Config { look: chosen().look, ..Default::default() }).unwrap();
        damage(&v, SETTINGS, 0);
        damage(&v, SPARE, 0);
        let c = settings_in(&v).unwrap();
        assert!(careful(&c) && mended(&v) == Some(Mended::New));
        assert_eq!(settings_in(&v).unwrap(), c, "also the next time");
        // Settings from before there was a copy.
        v.remove(SPARE);
        damage(&v, SETTINGS, 0);
        assert!(careful(&settings_in(&v).unwrap()) && mended(&v) == Some(Mended::New));
        // The key is another one now, and nothing can be opened any more.
        std::fs::write(v.place_of("key"), b"broken").unwrap();
        let again = vault_again("both");
        assert!(careful(&settings_in(&again).unwrap()) && mended(&again) == Some(Mended::New));
        // An older version has written the settings since, and not the copy.
        let mut on = chosen();
        (on.feeds.clipboard, on.general.updates) = (true, true);
        save_in(&again, &on).unwrap();
        damage(&again, SETTINGS, 3600);
        let c = settings_in(&again).unwrap();
        assert!(careful(&c) && c.look.tint == 0.4 && mended(&again) == Some(Mended::Old));
        again.destroy();
    }
    #[test]
    fn whoever_runs_still_knows_the_settings() {
        let v = vault("running");
        let mut a = Ledger::default();
        a.push(&v, &chosen()).unwrap();
        damage(&v, SETTINGS, 3600);
        damage(&v, SPARE, 0);
        let mut c = chosen();
        c.home.focus_minutes = 45;
        assert_eq!(a.push(&v, &c).unwrap().0, c);
        assert_eq!((settings_in(&v).unwrap(), mended(&v)), (c.clone(), Some(Mended::Copy)));
        // Two at once.
        for _ in 0..20 {
            damage(&v, SETTINGS, 0);
            std::thread::scope(|s| {
                let all: Vec<_> = (0..4).map(|_| s.spawn(|| settings_in(&vault_again("running")).unwrap())).collect();
                assert!(all.into_iter().all(|t| t.join().unwrap() == c));
            });
        }
        v.destroy();
    }
    #[test]
    fn what_is_cleared_or_imported_does_not_come_back() {
        let v = vault("cleared");
        save_in(&v, &chosen()).unwrap();
        damage(&v, SETTINGS, 0);
        settings_in(&v).unwrap();
        clear(&v, Kind::All);
        assert!(!v.exists(SPARE) && !v.exists(SETTINGS) && !v.exists(MENDED));
        assert_eq!((settings_in(&v).unwrap(), mended(&v)), (Config::default(), None));
        // After an import the copy is that of the import, and there is nothing left to say.
        save_in(&v, &chosen()).unwrap();
        damage(&v, SETTINGS, 0);
        settings_in(&v).unwrap();
        let mut new = chosen();
        new.look.tint = 0.6;
        save_in(&v, &new).unwrap();
        assert_eq!(mended(&v), None);
        damage(&v, SETTINGS, 0);
        assert_eq!(settings_in(&v).unwrap(), new);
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
