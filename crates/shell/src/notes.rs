//! What is done with the sticky notes. They belong to their window, a program of its own, but the bar is there even when that is hidden:
//! it reads them, rings when the time of one has come, and tells the window what was answered. Without the window it writes that down itself.
use crate::app::{App, Tick};
use crate::kept;
use crate::state::*;
use crate::views::topic;
use crate::win::{self, Call as Word, Role};
use smooth_core::date::{minutes, Date};
use smooth_core::i18n::{capital, long_date, span, tr};
use smooth_core::stickies::{on_day, Stickies};
use smooth_core::{edit::TextBox, quickadd};
use smooth_platform::calls::Call;
use smooth_platform::{util, vault};
use std::time::SystemTime;
use windows::Win32::UI::WindowsAndMessaging::MB_ICONEXCLAMATION;

/// How long an alarm can sleep, in minutes.
const SLEEPS: [i64; 5] = [5, 10, 30, 60, 1440];
/// It is heard again every minute, but not forever.
const TIMES: u8 = 5;

#[derive(Default)]
pub struct Alarms {
    /// When what the bar knows was written.
    read: Option<Vec<Option<SystemTime>>>,
    /// How often it is still heard.
    left: u8,
    /// What has rung in the window of the notes, where there is no bar.
    rung: Vec<(u32, i64)>,
}

fn beep() {
    unsafe {
        let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONEXCLAMATION);
    }
}
/// The first line of a note, and when it rings.
fn said(st: &State, text: &str, at: i64) -> (String, String) {
    let title = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(tr("Sticky notes"));
    let (day, time) = (Date::of(at), st.clock(minutes(at)));
    (title.to_string(), if day == st.today() { time } else { format!("{}, {time}", capital(&long_date(day))) })
}
/// The answer to a note that has rung.
fn answered(all: &mut Stickies, what: Word, more: usize, now: i64) {
    let id = more as u32;
    match what {
        Word::NoteDone => all.complete(id, true, now),
        // To the minute, like all of them.
        Word::NoteLater => all.ring_at(id, Some((now / 60 + (more >> 32).max(1) as i64) * 60)),
        _ => all.ring_at(id, None),
    };
}

impl App {
    /// The bar looks whether the time of a note has come. `again`: a minute is over, so those that wait are heard once more.
    pub fn ring_notes(&mut self, again: bool) {
        let v = vault::own();
        let stamp = v.stamps(&[kept::STICKIES]);
        if self.alarms.read.as_ref() != Some(&stamp) {
            // If it cannot be read right now, the next minute will do.
            if let Ok(mut s) = v.load::<Stickies>(kept::STICKIES) {
                s.repair();
                (self.st.stickies, self.alarms.read) = (s, Some(stamp));
            }
        }
        let st = &self.st;
        let sleeps: Vec<String> = SLEEPS.iter().map(|m| span(m * 60)).collect();
        let ring = |s: &smooth_core::stickies::Sticky| {
            let at = s.alarm.unwrap_or(0);
            let (title, body) = said(st, &s.text, at);
            let key = format!("note {} {at}", s.id);
            let chosen = st.rings.iter().find(|r| r.key == key).map_or(1, |r| r.chosen);
            let buttons = [tr("Complete"), tr("Snooze"), tr("Dismiss")].map(String::from).into();
            Call { key, app: tr("Sticky notes").into(), title, body, buttons, choices: sleeps.clone(), chosen, more: false }
        };
        let all: Vec<Call> = st.stickies.due(util::local_now()).into_iter().rev().map(ring).collect();
        let new = all.iter().rfind(|c| !st.rings.iter().any(|o| o.key == c.key)).cloned();
        if all != self.st.rings {
            self.st.rings = all;
            self.dirty |= topic::NOTES;
        }
        if let Some(c) = &new {
            self.alarms.left = TIMES;
            crate::uia::announce(self, &format!("{}: {}. {}. {}", c.app, c.title, c.body, c.buttons.join(", ")));
            // It matters more than what the pill is saying.
            self.st.toast = None;
        }
        if (new.is_some() || again) && !self.st.rings.is_empty() && self.alarms.left > 0 {
            self.alarms.left -= 1;
            beep();
        }
    }
    /// A button of a note that rings was pressed, or its words: then it is shown.
    pub fn answer_note(&mut self, key: &str, button: Option<usize>) {
        let Some(at) = self.st.rings.iter().position(|c| c.key == key) else { return };
        let call = self.st.rings.remove(at);
        self.dirty |= topic::NOTES;
        let Some(id) = key.split(' ').nth(1).and_then(|n| n.parse::<u32>().ok()) else { return };
        let (what, more) = match button {
            Some(0) => (Word::NoteDone, id as usize),
            Some(1) => (Word::NoteLater, id as usize | (SLEEPS[call.chosen.min(SLEEPS.len() - 1)] as usize) << 32),
            _ => (Word::NoteSeen, id as usize),
        };
        let now = util::local_now();
        answered(&mut self.st.stickies, what, more, now);
        if win::tell(Role::Notes, what, more).is_none() {
            let v = vault::own();
            let done = v.turn(|| {
                let mut all = v.load::<Stickies>(kept::STICKIES)?;
                all.repair();
                answered(&mut all, what, more, now);
                v.save(kept::STICKIES, &all)
            });
            if done.is_err() {
                self.say(tr("Your changes could not be saved"), tr("The disk may be full. Smooth tries again."));
            }
        }
        if button.is_none() && win::tell(Role::Notes, Word::NoteShow, id as usize).is_none() {
            self.set(|c| c.stickies.show = true);
        }
    }
    /// The bar has something about a note that has rung.
    pub fn note_answered(&mut self, what: Word, more: usize) {
        if what == Word::NoteShow {
            self.fold(false);
            return self.show_note(more as u32);
        }
        // What is being written stays, and so does the place in it.
        answered(&mut self.st.stickies, what, more, util::local_now());
        // Nobody goes on writing on one that was just completed.
        let id = more as u32;
        if what == Word::NoteDone && matches!(self.st.field, Some(Field::Sticky(n) | Field::StickyTime(n)) if n == id) {
            self.set_field(None);
        }
        self.stickies_changed();
        self.save();
    }
    fn show_note(&mut self, id: u32) {
        let Some(s) = self.st.stickies.get(id) else { return };
        let today = self.st.today();
        self.st.desk.notes.tab = match s.open() {
            true if s.now(today) => NoteTab::Now,
            true => NoteTab::Planned,
            false => NoteTab::History,
        };
        self.write_in(id);
        if let Some(s) = self.screens.first() {
            s.raise();
        }
        self.dirty |= topic::VIEW | topic::LISTS;
    }
    /// Without a bar the window of the notes rings itself.
    pub fn ring_alone(&mut self) {
        if self.st.desk.running {
            return;
        }
        let new = |s: &&smooth_core::stickies::Sticky| !self.alarms.rung.contains(&(s.id, s.alarm.unwrap_or(0)));
        let Some((id, at, text)) = self.st.stickies.due(self.st.now).into_iter().find(new).map(|s| (s.id, s.alarm.unwrap_or(0), s.text.clone())) else { return };
        self.alarms.rung.push((id, at));
        let (title, body) = said(&self.st, &text, at);
        if self.st.desk.folded {
            self.fold(false);
        }
        self.say(&title, &body);
        beep();
    }

    /// Every note has a field with what is on it, and the one whose alarm is being set one with the time.
    pub fn fill_stickies(&mut self) {
        let st = &mut self.st;
        for s in &st.stickies.all {
            let f = Field::Sticky(s.id);
            if st.field != Some(f) {
                st.drafts.insert(f, f.with(&s.text));
            }
        }
        if let Some((id, NoteTool::Alarm)) = st.desk.notes.tool {
            let f = Field::StickyTime(id);
            let t = st.stickies.get(id).and_then(|s| s.alarm).map_or(String::new(), |a| st.clock(minutes(a)));
            if st.field != Some(f) {
                st.drafts.insert(f, TextBox::new(&t));
            }
        }
        self.dirty |= topic::LISTS | topic::VIEW;
    }
    fn stickies_changed(&mut self) {
        self.fill_stickies();
        self.unsaved.stickies = true;
        self.after(Tick::Save, 300);
    }
    fn write_in(&mut self, id: u32) {
        self.set_field(Some(Field::Sticky(id)));
        if let Some(h) = self.handle() {
            self.keep_open(h);
        }
        self.reveal = true;
    }
    /// What somebody has written as the time of an alarm, maybe with a day.
    pub fn note_time(&mut self, id: u32, text: &str) {
        let now = util::local_now();
        let had = self.st.stickies.get(id).and_then(|s| s.alarm);
        let (today, page) = (Date::of(now), Date::of(had.unwrap_or(now)));
        // It only understands something to do with a time.
        let same = had.is_some_and(|h| self.st.clock(minutes(h)) == text.trim());
        let read = quickadd::parse(&format!("x {text}"), today, page).filter(|e| e.title == "x" && !same);
        if let Some((day, m)) = read.and_then(|e| Some((e.day, e.minutes?))) {
            // Earlier than now is tomorrow.
            let at = if day.at(m) > now { day.at(m) } else { today.add(1).at(m) };
            if had.is_none_or(|h| h / 60 != at / 60) && self.st.stickies.ring_at(id, Some(at)) {
                self.unsaved.stickies = true;
                self.after(Tick::Save, 300);
            }
        }
        // It says again what counts.
        self.st.field = None;
        self.fill_stickies();
    }
    pub fn stickies(&mut self, a: Act) {
        self.set_field(None);
        let (now, today) = (util::local_now(), self.st.today());
        let (all, view) = (&mut self.st.stickies, &mut self.st.desk.notes);
        let was = all.clone();
        match a {
            Act::StickyAdd => {
                let planned = view.tab == NoteTab::Planned;
                let day = planned.then(|| today.add(1));
                let Some(id) = all.add(now, day) else {
                    return self.say(tr("There is no room for more notes"), tr("Complete some of them, or throw them away"));
                };
                view.tool = planned.then_some((id, NoteTool::Day));
                (view.tab, view.month) = (if planned { NoteTab::Planned } else { NoteTab::Now }, day);
                self.stickies_changed();
                return self.write_in(id);
            }
            Act::StickyBack => {
                all.put_back();
            }
            Act::StickyDelete(id) => all.throw(id),
            Act::StickyDone(id, on) => {
                // Nobody has to remember an empty one.
                if all.get(id).is_some_and(|s| s.text.trim().is_empty()) {
                    all.throw(id);
                } else {
                    all.complete(id, on, now);
                }
            }
            Act::StickyColour(id, n) => {
                all.recolour(id, n);
            }
            Act::StickyLook(id, l) => {
                all.restyle(id, l);
            }
            Act::StickyDay(id, d) => {
                all.plan(id, d);
                // It stays in sight.
                if let Some(s) = all.get(id).filter(|_| view.tab != NoteTab::History) {
                    view.tab = if s.now(today) { NoteTab::Now } else { NoteTab::Planned };
                }
            }
            Act::StickyRing(id, r) => {
                let had = all.get(id).and_then(|s| s.alarm);
                let at = match (r, had) {
                    (Ring::Off, _) => None,
                    (Ring::Day(d), _) => Some(on_day(d, had, now)),
                    (Ring::By(_), None) => Some(on_day(today, None, now)),
                    (Ring::By(m), Some(a)) => Some(if a + m * 60 > now { a + m * 60 } else { a }),
                };
                all.ring_at(id, at);
                view.month = at.map(Date::of).or(view.month);
            }
            Act::StickyTool(id, t) => {
                view.tool = Some((id, t)).filter(|t| view.tool != Some(*t));
                let s = all.get(id);
                view.month = match t {
                    NoteTool::Alarm => s.and_then(|s| s.alarm).map(Date::of),
                    _ => s.and_then(|s| s.day),
                }
                .filter(|d| *d > today);
                self.reveal = view.tool.is_some();
            }
            Act::StickyMonth(n) => view.month = Some(view.month(today).add_months(n).max(Date::new(today.y, today.m, 1))),
            Act::StickyTab(t) => (view.tab, view.tool, view.pages) = (t, None, 0),
            Act::StickyWhich(w) => (view.which, view.pages) = (w, 0),
            Act::StickyMore => view.pages += 1,
            _ => return,
        }
        if self.st.stickies != was {
            self.stickies_changed();
        } else {
            self.fill_stickies();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_note_that_has_rung_is_answered() {
        let now = Date::new(2026, 12, 31).at(600) + 42;
        let mut all = Stickies::default();
        let id = all.add(now, None).unwrap();
        all.write(id, "Call");
        all.ring_at(id, Some(now - 42));
        let more = id as usize;
        answered(&mut all, Word::NoteLater, more | 10 << 32, now);
        assert_eq!(all.get(id).unwrap().alarm, Some(now - 42 + 600), "to the minute");
        assert!(all.due(now).is_empty() && all.due(now + 600).len() == 1);
        answered(&mut all, Word::NoteSeen, more, now);
        assert!(all.get(id).is_some_and(|s| s.open() && s.alarm.is_none()));
        answered(&mut all, Word::NoteDone, more, now);
        assert_eq!(all.get(id).unwrap().done, Some(now));
        // One that is gone by now changes nothing.
        let was = all.clone();
        answered(&mut all, Word::NoteDone, 77, now);
        assert_eq!(all, was);
    }
    #[test]
    fn it_says_its_first_line_and_the_time() {
        let _english = crate::render::english();
        let mut st = crate::render::demo(true, None, None);
        st.now = Date::new(2026, 12, 31).at(600);
        assert_eq!(said(&st, "\n  Call Nora \nabout the boat", st.now), ("Call Nora".into(), "10:00".into()));
        // It was missed while the computer was off.
        assert_eq!(said(&st, "", st.now - 86_400), ("Sticky notes".into(), "Wednesday, December 30, 10:00".into()));
    }
}
