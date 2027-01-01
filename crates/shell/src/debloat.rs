//! The switches against what Windows does for its maker, for their page in the settings. Read on a thread while that page is open, and at no other time.
use crate::app::App;
use crate::jobs::{Link, Msg};
use crate::kept;
use crate::state::{Page, Pane, What};
use crate::views::{debloat as view, topic};
use smooth_core::debloat::{self as core, Book, Extra, Id, Look, Pretend, State, Trouble, Troubles, Undo, Value};
use smooth_core::i18n::tr;
use smooth_core::startup::Now;
use smooth_platform::{debloat as os, util, vault};
use std::cell::Cell;
use std::sync::Mutex;

/// What can be done on the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Look,
    Switch(Id, bool),
    AllBack,
    Remove(Extra),
}
/// What the page shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub states: Vec<(Id, State)>,
    /// What was changed here before cannot be read.
    pub lost: bool,
    pub apps: Vec<(Extra, Is)>,
}
/// One of the apps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Is {
    /// What it takes now.
    There(Now),
    Going,
    /// Removed since Smooth was started.
    Gone,
}

/// What is to be switched, in the order it was asked for.
static WANTED: Mutex<Vec<Do>> = Mutex::new(vec![]);
/// One at a time. An automatic check leaves the settings of Windows alone, and its changes are only in here.
static OVER: Mutex<Vec<(Id, Value)>> = Mutex::new(vec![]);
static APPS: Mutex<Vec<(Extra, Is)>> = Mutex::new(vec![]);

struct Shelf;
impl Book for Shelf {
    fn turn(&mut self, f: &mut dyn FnMut(&mut Undo)) -> Result<(), String> {
        let v = vault::own();
        // The bar and the manager have the same page.
        v.turn(|| {
            let was = v.load::<core::Saved>(kept::DEBLOAT).map_err(|e| e.to_string())?;
            let mut u = was.checked();
            f(&mut u);
            let now = u.saved();
            if now == was {
                Ok(())
            } else {
                v.save(kept::DEBLOAT, &now).map_err(|e| e.to_string())
            }
        })
    }
    fn now(&self) -> u64 {
        util::now() as u64
    }
    fn lost(&self) -> bool {
        vault::own().has_aside(kept::DEBLOAT)
    }
    fn forgive(&mut self) {
        vault::own().forget_aside(kept::DEBLOAT);
    }
}
/// Switch some of them, and see how all of them are then. Nobody else begins before `then` is done, so that the last answer is the newest.
fn work<R>(want: impl FnOnce(&dyn Fn() -> Vec<Id>) -> Vec<(Id, bool)>, then: impl FnOnce(Look, Troubles) -> R) -> R {
    let mut over = OVER.lock().unwrap_or_else(|e| e.into_inner());
    let w = os::windows();
    fn go(s: &mut impl core::Store, w: &core::Windows, want: impl FnOnce(&dyn Fn() -> Vec<Id>) -> Vec<(Id, bool)>) -> (Look, Troubles) {
        let all = want(&|| core::look(s, &mut Shelf, w).changed());
        let bad = if all.is_empty() { vec![] } else { core::switch(s, &mut Shelf, w, &all) };
        (core::look(s, &mut Shelf, w), bad)
    }
    let (look, bad) = if crate::install::checking() { go(&mut Pretend { under: os::Registry::default(), over: &mut over }, &w, want) } else { go(&mut os::Registry::default(), &w, want) };
    then(look, bad)
}
/// The last wish for each of them.
fn wishes(all: Vec<Do>, changed: &dyn Fn() -> Vec<Id>) -> Vec<(Id, bool)> {
    let mut out: Vec<(Id, bool)> = vec![];
    for d in all {
        let these = match d {
            Do::Switch(id, on) => vec![(id, on)],
            Do::AllBack => {
                out.iter_mut().for_each(|x| x.1 = false);
                changed().into_iter().map(|id| (id, false)).collect()
            }
            Do::Look | Do::Remove(_) => vec![],
        };
        for (id, on) in these {
            match out.iter_mut().find(|x| x.0 == id) {
                Some(x) => x.1 = on,
                None => out.push((id, on)),
            }
        }
    }
    out
}
fn apps() -> Vec<(Extra, Is)> {
    let there = os::extras();
    let mut mine = APPS.lock().unwrap();
    // Somebody may have installed it again.
    mine.retain(|m| m.1 == Is::Going || !there.iter().any(|t| t.0 == m.0) || crate::install::checking());
    let all = |e: Extra| mine.iter().find(|m| m.0 == e).copied().or_else(|| there.iter().find(|t| t.0 == e).map(|t| (e, Is::There(t.1))));
    Extra::ALL.into_iter().filter_map(all).collect()
}
fn ask(link: &Link, what: Do) {
    let link = link.clone();
    if let Do::Remove(e) = what {
        // It takes its time, and nobody else has to wait for it.
        return util::thread("remove", move || {
            let set = |s| {
                let mut a = APPS.lock().unwrap();
                a.retain(|x| x.0 != e);
                a.extend(s);
            };
            set(Some((e, Is::Going)));
            let done = if crate::install::checking() { Ok(()) } else { os::remove(e) };
            set(done.is_ok().then_some((e, Is::Gone)));
            link.send(Msg::Removed(e, done));
        });
    }
    WANTED.lock().unwrap().push(what);
    util::thread("debloat", move || {
        let idle = Cell::new(false);
        let want = |changed: &dyn Fn() -> Vec<Id>| {
            let all = std::mem::take(&mut *WANTED.lock().unwrap());
            idle.set(all.is_empty());
            wishes(all, changed)
        };
        work(want, |l, bad| {
            // Whoever was before has done it as well.
            if !idle.get() {
                link.send(Msg::Debloat(Found { states: l.states, lost: l.lost, apps: apps() }, bad));
            }
        });
    });
}
fn why(t: &Trouble) -> String {
    match t {
        Trouble::Unfit => tr("Needs a newer Windows").into(),
        Trouble::Odd => tr("Its switch cannot be read").into(),
        Trouble::Unsaved(e) => format!("{} {e}", tr("Nothing was changed, because the way back could not be saved.")).trim().into(),
        Trouble::Refused(e) if e.is_empty() => tr("Windows did not take the change").into(),
        Trouble::Refused(e) => e.clone(),
        Trouble::Elsewhere => tr("Something else has switched it since, so it stays as it is").into(),
    }
}
fn names(l: &Look) -> Vec<&'static str> {
    l.changed().into_iter().map(|id| view::words(id).0).collect()
}
/// What is changed now, by the names on the page, and whether there may be more that nobody can tell. For the uninstaller.
pub fn changed() -> (Vec<&'static str>, bool) {
    work(|_| vec![], |l, _| (names(&l), l.lost))
}
/// Put all of it back. Names what is still changed after that.
pub fn all_back() -> Vec<&'static str> {
    work(|changed| wishes(vec![Do::AllBack], changed), |l, _| names(&l))
}
/// Whatever there is of an app, by what the ids of its package begin with.
fn of_family<'a>(family: &str, ids: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for id in ids {
        let of = id.split_once('!').is_some_and(|i| i.0.eq_ignore_ascii_case(family));
        if of && !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

impl App {
    pub fn lists_debloat(&self) -> bool {
        matches!(self.panel(), Some(What::Settings(Page::Debloat) | What::Manager(Pane::Set(Page::Debloat))))
    }
    /// The page was opened, or may be out of date. Anywhere else there is nothing to know.
    pub fn look_at_debloat(&mut self) {
        if self.lists_debloat() {
            ask(&self.link, Do::Look);
        } else {
            self.st.debloat = None;
        }
    }
    pub fn debloat(&mut self, d: Do) {
        if let Some(f) = &mut self.st.debloat {
            // It moves at once. What is really there follows.
            match &d {
                Do::Switch(id, on) => f.states.iter_mut().filter(|s| s.0 == *id).for_each(|s| s.1 = if *on { State::On } else { State::Off }),
                Do::Remove(e) => f.apps.iter_mut().filter(|a| a.0 == *e).for_each(|a| a.1 = Is::Going),
                Do::Look | Do::AllBack => {}
            }
            self.dirty |= topic::VIEW;
        }
        ask(&self.link, d);
    }
    pub fn debloat_read(&mut self, found: Found, bad: Troubles) {
        let said = match bad.as_slice() {
            [] => None,
            [(id, t)] => Some(format!("{}: {}", view::words(*id).0, why(t))),
            all => Some(all.iter().map(|b| view::words(b.0).0).collect::<Vec<_>>().join(", ")),
        };
        if let Some(body) = said {
            self.say(tr("That did not work"), &body);
        }
        if self.lists_debloat() {
            self.st.debloat = Some(found);
            self.dirty |= topic::VIEW;
        }
    }
    pub fn removed(&mut self, e: Extra, done: Result<(), String>) {
        match done {
            Ok(()) => {
                // It leaves the pins as well, like every other app, also if the list of apps is already without it.
                let bar = &self.st.cfg.bar;
                let pins = self.st.pins().iter().chain(bar.start_pins.iter().flatten()).chain(bar.folders.iter().flat_map(|f| &f.apps));
                let ids = of_family(e.family(), self.st.apps.iter().map(|a| &a.id).chain(pins));
                for id in &ids {
                    self.message(Msg::Uninstalled(id.clone(), view::app(e).0.into(), Ok(())));
                }
                if ids.is_empty() {
                    self.say(&tr("{} is uninstalled").replace("{}", view::app(e).0), "");
                }
            }
            Err(m) => self.say(tr("That did not work"), &format!("{} {m}", view::app(e).0)),
        }
        self.look_at_debloat();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_go_by_the_family_of_an_app() {
        let f = Extra::Clipchamp.family();
        let ids = [format!("{f}!App"), "notepad".into(), format!("{}!App", f.to_lowercase()), format!("{f}2!App"), format!("{f}!App"), f.to_string(), format!("{f}!Other")];
        assert_eq!(of_family(f, ids.iter()), [&ids[0], &ids[2], &ids[6]].map(String::from));
    }
    #[test]
    fn whoever_is_quick_gets_the_last_wish() {
        let w = |all: Vec<Do>| wishes(all, &|| vec![Id::Web, Id::AdId]);
        assert_eq!(w(vec![Do::Look]), []);
        assert_eq!(w(vec![Do::Switch(Id::Recall, true), Do::Switch(Id::Recall, false)]), [(Id::Recall, false)]);
        assert_eq!(w(vec![Do::Switch(Id::Recall, true), Do::AllBack, Do::Switch(Id::Web, true)]), [(Id::Recall, false), (Id::Web, true), (Id::AdId, false)]);
    }
}
