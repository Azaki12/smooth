//! What starts with Windows, for its page in the settings. It is read on a thread while that page is open, and at no other time.
use crate::app::App;
use crate::jobs::{Link, Msg};
use crate::kept;
use crate::state::{Page, Pane, What};
use crate::views::topic;
use smooth_core::i18n::tr;
use smooth_core::startup::{self as core, Ask, Back, Entry, Kept, Key, Pretend, Trouble, Undo, Wish};
use smooth_platform::{startup as os, util, vault};
use std::sync::Mutex;

/// What can be done on the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Look,
    Switch(Key, bool),
    Back(Key),
    AllBack,
    TaskManager,
}
/// What did not work, and with which entry.
pub type Troubles = Vec<(Key, Trouble)>;

/// What was asked for, in that order. Nothing is left out when somebody is quick.
static WANTED: Mutex<Vec<Do>> = Mutex::new(vec![]);
/// One at a time. An automatic check leaves what starts with Windows alone, and its changes are only in here.
static OVER: Mutex<Vec<(Key, Kept)>> = Mutex::new(vec![]);

pub fn ask(link: &Link, what: Do) {
    WANTED.lock().unwrap().push(what);
    let link = link.clone();
    util::thread("startup", move || {
        let mut over = OVER.lock().unwrap_or_else(|e| e.into_inner());
        let all = std::mem::take(&mut *WANTED.lock().unwrap());
        if all.is_empty() {
            // Whoever was before has done it as well.
            return;
        }
        // Sent before the next one may begin, so that the last answer is the newest.
        let (list, bad) = run(&mut over, all);
        link.send(Msg::Startup(list, bad));
    });
}
fn run(over: &mut Vec<(Key, Kept)>, all: Vec<Do>) -> (Vec<Entry>, Troubles) {
    if crate::install::checking() {
        work(&mut Pretend { under: os::Switches::default(), over }, all)
    } else {
        work(&mut os::Switches::default(), all)
    }
}
/// The entries that were switched off here and still are, by their names, and whether there may be more that nobody can tell. For the uninstaller.
pub fn switched_off() -> (Vec<(Key, String)>, bool) {
    let v = vault::own();
    if !v.exists(kept::STARTUP) && !v.has_aside(kept::STARTUP) {
        return (vec![], false);
    }
    let (list, _) = run(&mut OVER.lock().unwrap_or_else(|e| e.into_inner()), vec![Do::Look]);
    let lost = v.load::<Undo>(kept::STARTUP).is_err() || v.has_aside(kept::STARTUP);
    (off(&list), lost && list.iter().any(|e| e.on == Some(false) && e.back != Back::Yes))
}
fn off(list: &[Entry]) -> Vec<(Key, String)> {
    list.iter().filter(|e| e.on == Some(false) && e.back == Back::Yes).filter_map(|e| Some((e.key.clone()?, e.name.clone()))).collect()
}
/// Let these start again. Names those that still do not.
pub fn back_on(these: &[(Key, String)]) -> Vec<String> {
    let all = these.iter().map(|k| Do::Back(k.0.clone())).collect();
    let (list, _) = run(&mut OVER.lock().unwrap_or_else(|e| e.into_inner()), all);
    off(&list).into_iter().filter(|o| these.iter().any(|t| t.0 == o.0)).map(|o| o.1).collect()
}
fn work(s: &mut impl Ask, all: Vec<Do>) -> (Vec<Entry>, Troubles) {
    let v = vault::own();
    let load = || v.load::<Undo>(kept::STARTUP).map(Undo::checked).map_err(|e| e.to_string());
    let mut keep = |u: &Undo| v.save(kept::STARTUP, u).map_err(|e| e.to_string());
    // The bar and the manager have the same page.
    let done = v.turn(|| {
        let mut bad: Troubles = vec![];
        let mut undo = load()?;
        if undo.tidy(s, os::now()) {
            let _ = keep(&undo);
        }
        for d in &all {
            let done = match d {
                Do::Switch(k, on) if k.place.mine() => core::switch(s, &mut undo, &mut keep, &os::keys(), k, *on, os::now()),
                Do::Back(k) if k.place.mine() => core::back(s, &mut undo, &mut keep, &os::keys(), k),
                Do::AllBack => {
                    bad.extend(core::all_back(s, &mut undo, &mut keep, &os::keys()));
                    Ok(())
                }
                _ => Ok(()),
            };
            if let (Err(e), Some(k)) = (done, key(d)) {
                bad.push((k.clone(), e));
            }
        }
        let common = os::common();
        let want = wishes(&all, &undo.common(&common));
        if want.is_empty() {
            return Ok((vec![], bad, undo));
        }
        let was = undo.clone();
        let (todo, more) = core::plan(s, &mut undo, &common, &want, os::now());
        bad.extend(more);
        if undo != was {
            if let Err(e) = keep(&undo) {
                bad.extend(todo.into_iter().map(|c| (c.key, Trouble::Unsaved(e.clone()))));
                return Ok((vec![], bad, was));
            }
        }
        Ok((todo, bad, undo))
    });
    let (todo, mut bad, mut undo) = match done {
        Ok(d) => d,
        Err(e) => {
            // What is there cannot be read just now, and must not be replaced.
            let why = Trouble::Unsaved(e);
            return (os::list(s, &Undo::default()), all.iter().filter_map(key).map(|k| (k.clone(), why.clone())).collect());
        }
    };
    if !todo.is_empty() {
        // One question for all of them, and nobody has to wait for the vault while it is open.
        let said = s.ask(&todo);
        v.turn(|| {
            // If it cannot be written down now, the next look sees what there is to put back.
            let fresh = load();
            let known = fresh.is_ok();
            undo = fresh.unwrap_or(undo.clone());
            core::overtaken(&mut undo, &todo, &s.meanwhile());
            bad.extend(core::settle(s, &mut undo, &todo, &said));
            if known {
                let _ = keep(&undo);
            }
        });
    }
    (os::list(s, &undo), bad)
}
/// The last wish for each of the entries for everybody. `back`: those that can be put back.
fn wishes(all: &[Do], back: &[Key]) -> Vec<(Key, Wish)> {
    let mut out: Vec<(Key, Wish)> = vec![];
    for d in all {
        let these = match d {
            Do::Switch(k, on) => vec![(k.clone(), Wish::Be(*on))],
            Do::Back(k) => vec![(k.clone(), Wish::Back)],
            // Also what was only asked for a moment ago.
            Do::AllBack => out.iter().map(|o| &o.0).chain(back).map(|k| (k.clone(), Wish::Back)).collect(),
            Do::Look | Do::TaskManager => vec![],
        };
        for (k, w) in these.into_iter().filter(|x| !x.0.place.mine()) {
            out.retain(|o| !o.0.is(&k));
            out.push((k, w));
        }
    }
    out
}
fn key(d: &Do) -> Option<&Key> {
    match d {
        Do::Switch(k, _) | Do::Back(k) => Some(k),
        _ => None,
    }
}
fn why(t: &Trouble) -> String {
    match t {
        Trouble::NotMine => tr("It is no longer there").into(),
        Trouble::Odd => tr("Its switch cannot be read").into(),
        Trouble::Name => tr("Only Task Manager can switch this one, because of its name").into(),
        Trouble::Unsaved(e) => format!("{} {e}", tr("Nothing was changed, because the way back could not be saved.")).trim().into(),
        Trouble::Undone => tr("Something has switched it back at once").into(),
        Trouble::Refused(e) if e.is_empty() => tr("Windows did not take the change").into(),
        Trouble::Refused(e) => e.clone(),
        Trouble::Elsewhere => tr("Something else has switched it since, so it stays as it is").into(),
    }
}

impl App {
    /// Whether that page is what is shown.
    pub fn lists_startup(&self) -> bool {
        matches!(self.panel(), Some(What::Settings(Page::Startup) | What::Manager(Pane::Set(Page::Startup))))
    }
    /// The page was opened, or may be out of date. Anywhere else there is no list.
    pub fn look_at_startup(&mut self) {
        if self.lists_startup() {
            ask(&self.link, Do::Look);
        } else {
            self.st.startup = None;
        }
    }
    pub fn startup(&mut self, d: Do) {
        match &d {
            Do::TaskManager => {
                if self.run.hands_off {
                    return;
                }
                self.expect();
                self.close(false);
                return util::thread("task manager", || {
                    os::task_manager();
                });
            }
            // It moves at once. What is really there follows.
            Do::Switch(k, on) => {
                let all = self.st.startup.iter_mut().flatten();
                all.filter(|e| e.key.as_ref() == Some(k)).for_each(|e| e.on = Some(*on));
                self.dirty |= topic::VIEW;
            }
            _ => {}
        }
        ask(&self.link, d);
    }
    pub fn startup_read(&mut self, list: Vec<Entry>, bad: Troubles) {
        let name = |k: &Key| list.iter().find(|e| e.key.as_ref() == Some(k)).map_or(core::plain(k).to_string(), |e| e.name.clone());
        let said = bad.first().map(|(k, t)| {
            let names: Vec<String> = bad.iter().map(|b| name(&b.0)).collect();
            if bad.len() == 1 {
                format!("{}: {}", name(k), why(t))
            } else {
                names.join(", ")
            }
        });
        if let Some(body) = said {
            self.say(tr("That did not work"), &body);
        }
        // Smooth is one of them, and has a switch of its own.
        self.st.autostart = crate::install::autostart();
        if self.lists_startup() {
            self.st.startup = Some(list);
            self.dirty |= topic::VIEW;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::startup::Place;

    #[test]
    fn the_uninstaller_names_what_is_off_because_of_smooth() {
        let e = |name: &str, on, back| Entry { key: Some(Key::new(Place::Run, name)), name: name.into(), on, back, ..Default::default() };
        let all = [e("a", Some(false), Back::Yes), e("b", Some(true), Back::Yes), e("c", Some(false), Back::No), e("d", Some(false), Back::Overtaken), e("e", None, Back::No)];
        assert_eq!(off(&all), [(Key::new(Place::Run, "a"), "a".to_string())]);
    }
    #[test]
    fn whoever_refused_is_named() {
        assert_ne!(why(&Trouble::Undone), why(&Trouble::Refused(String::new())));
        assert_eq!(why(&Trouble::Refused("no room".into())), "no room");
    }
    #[test]
    fn the_last_wish_counts_and_is_asked_for_once() {
        let [a, b, mine] = [Key::new(Place::AllRun, "Sound Driver"), Key::new(Place::AllFolder, "b.lnk"), Key::new(Place::Run, "Tide Table")];
        let sw = |k: &Key, on| Do::Switch(k.clone(), on);
        assert_eq!(wishes(&[Do::Look, sw(&mine, false), Do::Back(mine.clone())], &[]), []);
        assert_eq!(wishes(&[sw(&a, false), sw(&b, false), sw(&a, true)], &[]), [(b.clone(), Wish::Be(false)), (a.clone(), Wish::Be(true))]);
        assert_eq!(wishes(&[sw(&a, false), Do::AllBack], std::slice::from_ref(&b)), [(a.clone(), Wish::Back), (b.clone(), Wish::Back)]);
        assert_eq!(wishes(&[Do::AllBack, sw(&b, false)], std::slice::from_ref(&b)), [(b, Wish::Be(false))]);
    }
}
