//! What starts with Windows, for its page in the settings. It is read on a thread while that page is open, and at no other time.
use crate::app::App;
use crate::jobs::{Link, Msg};
use crate::kept;
use crate::state::{Page, Pane, What};
use crate::views::topic;
use smooth_core::i18n::tr;
use smooth_core::startup::{self as core, Entry, Kept, Key, Pretend, Store, Trouble, Undo};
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
        let (list, bad) = if crate::install::checking() { work(&mut Pretend { under: os::Switches::default(), over: &mut over }, all) } else { work(&mut os::Switches::default(), all) };
        link.send(Msg::Startup(list, bad));
    });
}
fn work(s: &mut impl Store, all: Vec<Do>) -> (Vec<Entry>, Troubles) {
    let v = vault::own();
    // The bar and the manager have the same page.
    v.turn(|| {
        let mut bad: Troubles = vec![];
        let mut undo = match v.load::<Undo>(kept::STARTUP) {
            Ok(u) => u.checked(),
            Err(e) => {
                // What is there cannot be read just now, and must not be replaced.
                let why = Trouble::Unsaved(e.to_string());
                bad.extend(all.iter().filter_map(key).map(|k| (k.clone(), why.clone())));
                return (os::list(s, &Undo::default()), bad);
            }
        };
        let mut keep = |u: &Undo| v.save(kept::STARTUP, u).map_err(|e| e.to_string());
        for d in all {
            let done = match &d {
                Do::Switch(k, on) => core::switch(s, &mut undo, &mut keep, &os::keys(), k, *on, os::now()),
                Do::Back(k) => core::back(s, &mut undo, &mut keep, &os::keys(), k),
                Do::AllBack => {
                    bad.extend(core::all_back(s, &mut undo, &mut keep, &os::keys()));
                    Ok(())
                }
                Do::Look | Do::TaskManager => Ok(()),
            };
            if let (Err(e), Some(k)) = (done, key(&d)) {
                bad.push((k.clone(), e));
            }
        }
        (os::list(s, &undo), bad)
    })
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
        Trouble::Unsaved(e) => format!("{} {e}", tr("Nothing was changed, because the way back could not be saved.")).trim().into(),
        Trouble::Refused(e) if e.is_empty() => tr("Something has switched it back at once").into(),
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
