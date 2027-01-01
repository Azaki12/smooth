//! What is done with the sticky notes. They have a window, a program of its own, and single ones may have one each. The bar is there even
//! when those are hidden: it rings when the time of a note has come, tells in the morning what there is for the day, and finds them in the
//! search. Each of these programs changes the notes, and brings what it knows together with what the others have written.
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::*;
use crate::views::topic;
use crate::win::{self, Call as Word, Role};
use crate::{kept, pictures};
use smooth_core::date::{minutes, Date};
use smooth_core::i18n::{capital, long_date, span, tr};
use smooth_core::parcel::{self, Parcel};
use smooth_core::stickies::{self, on_day, Every, Stickies, Sticky, PICTURES};
use smooth_core::{edit, edit::TextBox, jotted, quickadd};
use smooth_platform::calls::Call;
use smooth_platform::clipboard::Clip;
use smooth_platform::hello::{self, Answer};
use smooth_platform::image::{self, Pixels};
use smooth_platform::{notify, sound, util, vault};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::UI::WindowsAndMessaging::MB_ICONEXCLAMATION;

/// How long an alarm can sleep, in minutes.
const SLEEPS: [i64; 5] = [5, 10, 30, 60, 1440];
/// It is heard again every minute, but not forever.
const TIMES: u8 = 5;
/// So many can have a window of their own: each is a program.
pub const WINDOWS: usize = 6;
/// How long what is locked can be read after somebody has looked at it, in milliseconds.
const OPEN: u64 = 5 * 60_000;
/// Whoever starts the computer later than that many minutes after the time for it is told nothing more.
const MORNING: i64 = 6 * 60;
/// For the sound of a note: none at all.
pub const SILENT: &str = "-";

/// What the window of the notes is opened for, as a number between programs: 1 to see them, 2 to write a new one, and from 3 on for one
/// of them.
pub const NEW: usize = 2;
pub fn wish(id: u32) -> usize {
    id as usize + 3
}

/// What waits until Windows has said who is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behind {
    /// Read what is locked.
    Read,
    Lock(u32),
    Unlock(u32),
}

#[derive(Default)]
pub struct Alarms {
    /// What this program knows to be on the disk, and when that was written.
    base: Stickies,
    read: Option<Vec<Option<SystemTime>>>,
    /// How often it is still heard.
    left: u8,
    /// What has rung in the window of the notes, where there is no bar.
    rung: Vec<(u32, i64)>,
    /// What the window of the notes is started for, once the settings say that it is there.
    pub wish: Option<usize>,
    /// Which single notes were given a window, and when.
    begun: Vec<(u32, Instant)>,
}
impl Alarms {
    pub fn new(base: Stickies) -> Alarms {
        Alarms { base, ..Default::default() }
    }
}

fn beep() {
    unsafe {
        let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONEXCLAMATION);
    }
}
/// How a note is called where there is room for a line.
pub fn title(s: &Sticky) -> String {
    match s.title() {
        _ if s.locked => tr("Locked note").into(),
        "" => tr("Sticky note").into(),
        t => t.into(),
    }
}
/// That, and when it rings.
fn said(st: &State, s: &Sticky, at: i64) -> (String, String) {
    let (day, time) = (Date::of(at), st.clock(minutes(at)));
    (title(s), if day == st.today() { time } else { format!("{}, {time}", capital(&long_date(day))) })
}
/// A single note has a window as long as it is one of those that are there today.
fn has_window(s: &Sticky, today: Date) -> bool {
    s.out && s.now(today)
}
/// What the bar says in the morning. `None`: there is nothing for today.
fn today(st: &State) -> Option<String> {
    const FEW: usize = 4;
    let day = st.today();
    let mut all = st.stickies.on(day);
    all.extend(st.stickies.overdue(day));
    let line = |s: &&Sticky| match s.time_on(day) {
        Some(a) => format!("{} {}", st.clock(minutes(a)), title(s)),
        None => title(s),
    };
    let mut v: Vec<String> = all.iter().take(FEW).map(line).collect();
    v.extend((all.len() > FEW).then(|| format!("+{}", all.len() - FEW)));
    (!v.is_empty()).then(|| v.join(" · "))
}
/// Pictures among these files, and the others.
fn sorted(files: Vec<String>) -> (Vec<String>, Vec<String>) {
    let picture = |f: &String| {
        let end = f.rsplit('.').next().unwrap_or("").to_lowercase();
        ["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff", "heic"].contains(&end.as_str())
    };
    files.into_iter().partition(picture)
}
/// The first ones that are any good, up to so many; how many were not looked at after that, and how many were no good.
fn up_to(room: usize, all: usize, one: impl Fn(usize) -> Option<String>) -> (Vec<String>, usize, usize) {
    let (mut names, mut bad) = (vec![], 0);
    for i in 0..all {
        if names.len() == room {
            return (names, all - i, bad);
        }
        match one(i) {
            Some(n) if names.contains(&n) => {}
            Some(n) => names.push(n),
            None => bad += 1,
        }
    }
    (names, 0, bad)
}
/// More of it, on lines of its own.
fn longer(text: &str, more: &str) -> String {
    match text.trim_end() {
        "" => more.into(),
        t => format!("{t}\n{more}"),
    }
}

impl App {
    /// Bring together what was changed here and what is on the disk by now, and tell the others. `false`: that did not work, and has to
    /// be done again.
    pub fn sync_notes(&mut self) -> bool {
        let v = vault::own();
        let (base, mut all) = (&self.alarms.base, self.st.stickies.clone());
        let done = v.turn(|| -> std::io::Result<(bool, Vec<_>)> {
            let read = kept::stickies(v)?;
            // What nobody can make sense of is written again, and so is a file that was damaged or removed while the notes are here.
            let (disk, broken) = read.map_or_else(|| (base.clone(), !base.all.is_empty() || v.exists(kept::STICKIES)), |d| (d, false));
            let was = (disk.all.clone(), disk.told);
            all.merge(base, disk);
            let new = broken || was != (all.all.clone(), all.told);
            if new {
                v.save(kept::STICKIES, &all)?;
            }
            Ok((new, v.stamps(&[kept::STICKIES])))
        });
        let Ok((wrote, stamp)) = done else { return false };
        let out: std::collections::BTreeSet<u32> = base.all.iter().chain(&all.all).filter(|s| s.out).map(|s| s.id).collect();
        self.alarms.read = Some(stamp);
        self.alarms.base = all.clone();
        if all != self.st.stickies {
            self.st.stickies = all;
            self.fill_stickies();
            self.dirty |= topic::AGENDA;
        }
        if wrote {
            let me = self.run.role;
            for r in [Role::Shell, Role::Notes].into_iter().chain(out.into_iter().map(Role::Slip)).filter(|r| *r != me) {
                win::tell(r, Word::Notes, 0);
            }
        }
        self.slip_over();
        true
    }
    /// Its note is completed, thrown away, or back among the others.
    pub fn slip_over(&mut self) {
        if let Role::Slip(id) = self.run.role {
            if !self.st.stickies.get(id).is_some_and(|s| has_window(s, self.st.today())) {
                self.quit();
            }
        }
    }
    /// The notes that have a window of their own get it.
    fn start_slips(&mut self) {
        let today = self.st.today();
        let all: Vec<u32> = self.st.stickies.all.iter().filter(|s| has_window(s, today)).map(|s| s.id).take(WINDOWS).collect();
        for id in all {
            let lately = self.alarms.begun.iter().any(|b| b.0 == id && b.1.elapsed() < Duration::from_secs(10));
            if !lately && !win::there(Role::Slip(id)) {
                self.alarms.begun.retain(|b| b.0 != id);
                self.alarms.begun.push((id, Instant::now()));
                let _ = crate::deeds::spawn(&Role::Slip(id).flag());
            }
        }
    }
    /// The bar looks whether the time of a note has come. `again`: a minute is over, so those that wait are heard once more.
    pub fn ring_notes(&mut self, again: bool) {
        if self.alarms.read.as_ref() != Some(&vault::own().stamps(&[kept::STICKIES])) {
            // If it cannot be read right now, the next minute will do.
            self.sync_notes();
        }
        self.start_slips();
        self.ring_again(util::local_now());
        let st = &self.st;
        let sleeps: Vec<String> = SLEEPS.iter().map(|m| span(m * 60)).collect();
        let ring = |s: &Sticky| {
            let at = s.rings().unwrap_or(0);
            let (title, body) = said(st, s, at);
            let key = format!("note {} {at}", s.id);
            let chosen = st.rings.iter().find(|r| r.key == key).map_or(1, |r| r.chosen);
            let buttons = [tr("Complete"), tr("Snooze"), tr("Dismiss")].map(String::from).into();
            Call { key, app: tr("Sticky notes").into(), title, body, buttons, choices: sleeps.clone(), chosen, more: false }
        };
        let due = st.stickies.due(util::local_now());
        let sounds: Vec<String> = due.iter().map(|s| s.sound.clone()).collect();
        // The last one is on top.
        let all: Vec<Call> = due.into_iter().map(ring).collect();
        let fresh = all.iter().rposition(|c| !st.rings.iter().any(|o| o.key == c.key));
        let new = fresh.map(|i| all[i].clone());
        // A new one is heard, and after that the one that is shown.
        let sound = fresh.map_or(sounds.last(), |i| sounds.get(i)).cloned().unwrap_or_default();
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
            self.sound_of(&sound);
        }
    }
    /// Those that repeat ring on their next day too, whether or not anybody has answered.
    fn ring_again(&mut self, now: i64) {
        if self.st.stickies.ring_again(now) {
            self.unsaved.stickies = true;
            self.after(Tick::Save, 0);
        }
    }
    fn sound_of(&self, name: &str) {
        // Checks are quiet.
        if name != SILENT && !self.run.hands_off && (name.is_empty() || !sound::play(name)) {
            beep();
        }
    }
    /// Once a day the bar tells what there is for it.
    pub fn morning(&mut self) {
        let (cfg, now, day) = (self.st.cfg.stickies, self.st.now, self.st.today());
        let late = minutes(now) - cfg.at as i64;
        if !cfg.morning || self.st.stickies.told == Some(day) || !(0..MORNING).contains(&late) {
            return;
        }
        let body = today(&self.st);
        if body.is_none() {
            // What is written later today does not have to be told to whoever has written it.
            self.st.stickies.told = Some(day);
            self.unsaved.stickies = true;
            self.after(Tick::Save, 0);
            return;
        }
        // Somebody should be there to see it, and nothing else in the way.
        let away = !self.run.hands_off && (util::idle_seconds() > 60 || self.game);
        if away || !self.st.cfg.general.welcomed && !self.run.hands_off || self.st.ringing().is_some() || self.st.toast.is_some() {
            return;
        }
        // Not while somebody wants to be left alone. The next minute will do.
        if self.quiet() {
            return;
        }
        let Some(body) = body else { return };
        self.st.stickies.told = Some(day);
        self.unsaved.stickies = true;
        self.after(Tick::Save, 0);
        let title = tr("Your notes for today");
        crate::uia::announce(self, &format!("{title}: {body}"));
        let n = notify::Note { id: 0, app: tr("Sticky notes").into(), aumid: String::new(), title: title.into(), body, at: util::now(), face: None, link: None, rings: false };
        self.st.toast = Some(Toast { note: n, until: Instant::now() + Duration::from_secs(20), to: To::Stickies });
        self.dirty |= topic::NOTES;
    }
    /// A button of a note that rings was pressed, or its words: then it is shown.
    pub fn answer_note(&mut self, key: &str, button: Option<usize>) {
        let Some(at) = self.st.rings.iter().position(|c| c.key == key) else { return };
        let call = self.st.rings.remove(at);
        self.dirty |= topic::NOTES;
        sound::stop();
        let Some(id) = key.split(' ').nth(1).and_then(|n| n.parse::<u32>().ok()) else { return };
        let (all, now) = (&mut self.st.stickies, util::local_now());
        match button {
            Some(0) => all.complete(id, true, now),
            // To the minute, like all of them.
            Some(1) => all.snooze(id, (now / 60 + SLEEPS[call.chosen.min(SLEEPS.len() - 1)]) * 60),
            _ => all.heard(id, now),
        };
        self.unsaved.stickies = true;
        self.save();
        if button.is_none() {
            self.go_to_note(id);
        }
    }
    /// Show the notes, and one of them; 0 for none in particular. The one with that window comes to the front, wherever this is.
    pub fn go_to_note(&mut self, id: u32) {
        if self.st.toast.as_ref().is_some_and(|t| matches!(t.to, To::Stickies)) {
            self.st.toast = None;
            self.dirty |= topic::NOTES;
        }
        let own = self.st.stickies.get(id).is_some_and(|s| s.out);
        if !(own && win::call(Role::Slip(id), Word::Show).is_some()) {
            self.ask_notes(wish(id));
        }
    }
    /// Something for the window of the notes, which may not be there yet.
    pub fn ask_notes(&mut self, wish: usize) {
        if self.run.role == Role::Notes {
            self.fold(false);
            return self.wished(wish);
        }
        if win::tell(Role::Notes, Word::NoteShow, wish).is_some() {
            return;
        }
        self.alarms.wish = Some(wish);
        if self.st.cfg.stickies.show {
            return self.start_beside(Role::Notes, true);
        }
        self.set(|c| c.stickies.show = true);
        self.save();
    }
    /// What this window was opened for.
    pub fn wished(&mut self, wish: usize) {
        if let Some(s) = self.screens.first().filter(|_| wish > 0) {
            s.raise();
        }
        match wish {
            0 | 1 => {}
            NEW => self.stickies(Act::StickyAdd),
            n => self.show_note((n - 3) as u32),
        }
    }
    fn show_note(&mut self, id: u32) {
        let Some(s) = self.st.stickies.get(id) else { return };
        let (today, open) = (self.st.today(), s.open());
        let tab = match open {
            true if s.now(today) => NoteTab::Now,
            true => NoteTab::Planned,
            false => NoteTab::History,
        };
        let view = &mut self.st.desk.notes;
        (view.tab, view.tag) = (tab, None);
        if open && !self.st.hidden(id) {
            self.write_in(id);
        }
        self.dirty |= topic::VIEW | topic::LISTS;
    }
    /// Every minute, in a window with notes.
    pub fn minute_of_notes(&mut self) {
        self.dirty |= topic::LISTS | topic::VIEW;
        self.look_after_lent(false);
        self.slip_over();
        if self.run.role == Role::Notes && !self.st.desk.running {
            self.start_slips();
            self.ring_alone();
        }
    }
    /// Without a bar the window of the notes rings itself.
    fn ring_alone(&mut self) {
        self.ring_again(self.st.now);
        let new = |s: &&Sticky| !self.alarms.rung.contains(&(s.id, s.rings().unwrap_or(0)));
        let Some(s) = self.st.stickies.due(self.st.now).into_iter().find(new).cloned() else { return };
        let at = s.rings().unwrap_or(0);
        self.alarms.rung.push((s.id, at));
        let (title, body) = said(&self.st, &s, at);
        if self.st.desk.folded {
            self.fold(false);
        }
        self.say(&title, &body);
        self.sound_of(&s.sound);
    }
    /// At the start: nobody needs empty ones, nor what belonged to those that are gone.
    pub fn tidy_notes(&mut self) {
        if !self.unread.is_empty() {
            return;
        }
        let (all, long) = (&mut self.st.stickies, self.st.now - 3600);
        let n = all.all.len();
        all.all.retain(|s| !s.blank() || s.made > long);
        kept::tidy_notes(vault::own(), all);
        if all.all.len() < n {
            self.stickies_changed();
        }
        if !win::slips().iter().any(|r| *r != self.run.role) {
            let _ = std::fs::remove_dir_all(pictures::lent_by(vault::own(), Role::Notes));
        }
    }

    /// Every note has a field with what is on it, and the one whose alarm is being set one with the time.
    pub fn fill_stickies(&mut self) {
        let st = &mut self.st;
        // What is locked is nowhere to be read.
        let hidden: Vec<u32> = st.stickies.all.iter().filter(|s| st.hidden(s.id)).map(|s| s.id).collect();
        for s in st.stickies.all.iter().filter(|s| !hidden.contains(&s.id)) {
            let f = Field::Sticky(s.id);
            let was = st.drafts.get(&f);
            if was.is_none_or(|t| t.text != s.text) {
                let mut t = f.with(&s.text);
                if let Some(caret) = was.filter(|_| st.field == Some(f)).map(|t| t.caret) {
                    t.place(caret.min(t.len()), false);
                }
                st.drafts.insert(f, t);
            }
        }
        let mut pics: Vec<String> = vec![];
        for id in &hidden {
            st.drafts.remove(&Field::Sticky(*id));
            pics.extend(st.stickies.get(*id).into_iter().flat_map(|s| s.pics.clone()));
        }
        if let Some((id, NoteTool::Alarm)) = st.desk.notes.tool {
            let f = Field::StickyTime(id);
            let t = st.stickies.get(id).and_then(|s| s.rings()).map_or(String::new(), |a| st.clock(minutes(a)));
            if st.field != Some(f) {
                st.drafts.insert(f, TextBox::new(&t));
            }
        }
        let gone = |f: Field| matches!(f, Field::Sticky(n) | Field::StickyTime(n) if self.st.stickies.get(n).is_none_or(|s| !s.open()) || hidden.contains(&n));
        if self.st.field.is_some_and(gone) {
            self.st.field = None;
        }
        // Nor is a picture of it that another program was given.
        if self.lending.is_over(&pics) {
            self.look_after_lent(false);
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
    /// Another text on a note, also while somebody writes on it. `caret`: where that goes on.
    fn rewrite(&mut self, id: u32, text: &str, caret: Option<usize>) {
        let (f, text) = (Field::Sticky(id), &stickies::kept(text));
        if self.st.field == Some(f) {
            let mut t = f.with(text);
            let at = caret.or(self.st.drafts.get(&f).map(|t| t.caret)).unwrap_or(t.len());
            t.place(at.min(t.len()), false);
            self.st.drafts.insert(f, t);
            self.dirty |= topic::EDIT;
            self.edited(f);
        } else if self.st.stickies.write(id, text) {
            self.stickies_changed();
        }
    }
    /// Enter on a note: a list goes on. `false`: it is no note.
    pub fn enter_on_note(&mut self, f: Field) -> bool {
        let (Field::Sticky(_), Some(t)) = (f, self.st.drafts.get_mut(&f)) else { return false };
        // What is chosen gives way first.
        t.insert("");
        let (gone, new) = jotted::enter(&t.text, t.caret);
        put(t, gone, &new);
        true
    }
    /// `[] ` and a word is something to tick.
    pub fn typed_on_note(&mut self, f: Field) {
        if let (Field::Sticky(_), Some(t)) = (f, self.st.drafts.get_mut(&f)) {
            if let Some((gone, new)) = jotted::typed(&t.text, t.caret) {
                put(t, gone, &new);
            }
        }
    }
    /// What somebody has written as the time of an alarm, maybe with a day.
    pub fn note_time(&mut self, id: u32, text: &str) {
        let now = util::local_now();
        let had = self.st.stickies.get(id).and_then(|s| s.rings());
        let (today, page) = (Date::of(now), Date::of(had.unwrap_or(now).max(now)));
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
        // What is chosen on it right now.
        let among = match (&a, self.st.field) {
            (Act::StickyList(id), Some(Field::Sticky(on))) if *id == on => self.st.drafts.get(&Field::Sticky(on)).map(|t| t.selection()).filter(|s| s.0 != s.1),
            _ => None,
        };
        match a {
            // These leave the keyboard where it is.
            Act::StickyTick(id, at) => {
                self.look_again();
                let text = self.st.stickies.get(id).filter(|_| !self.st.hidden(id)).map(|s| jotted::tick(&s.text, at));
                return text.into_iter().for_each(|t| self.rewrite(id, &t, None));
            }
            Act::StickyGo(id) => return self.go_to_note(id),
            _ => {}
        }
        self.set_field(None);
        self.look_again();
        let (now, today) = (util::local_now(), self.st.today());
        let (all, view) = (&mut self.st.stickies, &mut self.st.desk.notes);
        let was = all.clone();
        match a {
            Act::StickyAdd => {
                // Somebody else may just have begun one.
                self.sync_notes();
                let (all, view) = (&mut self.st.stickies, &mut self.st.desk.notes);
                let planned = view.tab == NoteTab::Planned;
                let day = planned.then(|| today.add(1));
                let Some(id) = all.add(now, day) else {
                    return self.say(tr("There is no room for more notes"), tr("Complete some of them, or throw them away"));
                };
                view.tool = planned.then_some((id, NoteTool::Day));
                (view.tab, view.month, view.tag) = (if planned { NoteTab::Planned } else { NoteTab::Now }, day, None);
                self.stickies_changed();
                self.save();
                return self.write_in(id);
            }
            Act::StickyBack => {
                all.put_back();
            }
            Act::StickyDelete(id) => all.throw(id),
            Act::StickyDone(id, on) => {
                // Nobody has to remember an empty one.
                if all.get(id).is_some_and(|s| s.blank()) {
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
                if all.get(id).is_some_and(|s| s.day.is_none() && s.alarm.is_none()) {
                    all.repeat(id, Every::Never);
                }
                // It stays in sight.
                if let Some(s) = all.get(id).filter(|_| view.tab != NoteTab::History) {
                    view.tab = if s.now(today) { NoteTab::Now } else { NoteTab::Planned };
                }
            }
            Act::StickyRing(id, r) => {
                let had = all.get(id).and_then(|s| s.rings());
                let at = match (r, had) {
                    (Ring::Off, _) => None,
                    (Ring::Day(d), _) => Some(on_day(d, had, now)),
                    (Ring::By(_), None) => Some(on_day(today, None, now)),
                    (Ring::By(m), Some(a)) => Some(if a + m * 60 > now { a + m * 60 } else { a }),
                };
                all.ring_at(id, at);
                if at.is_none() && all.get(id).is_some_and(|s| s.day.is_none()) {
                    all.repeat(id, Every::Never);
                }
                view.month = at.map(Date::of).or(view.month);
            }
            Act::StickyEvery(id, e) => {
                if all.get(id).is_some_and(|s| s.day.is_none() && s.alarm.is_none()) {
                    all.plan(id, Some(today));
                }
                all.repeat(id, e);
            }
            Act::StickySound(id, name) => {
                all.sound(id, &name);
                self.hear(&name);
            }
            Act::StickyTool(id, t) => {
                view.tool = Some((id, t)).filter(|t| view.tool != Some(*t));
                let s = all.get(id);
                view.month = match t {
                    NoteTool::Alarm => s.and_then(|s| s.rings()).map(Date::of),
                    _ => s.and_then(|s| s.day),
                }
                .filter(|d| *d > today);
                self.reveal = view.tool.is_some();
            }
            Act::StickyMonth(n) => view.month = Some(view.month(today).add_months(n).max(Date::new(today.y, today.m, 1))),
            Act::StickyTab(t) => (view.tab, view.tool, view.pages) = (t, None, 0),
            Act::StickyWhich(w) => (view.which, view.pages) = (w, 0),
            Act::StickyOnly(tag) => view.tag = tag,
            Act::StickyMore => view.pages += 1,
            Act::StickyTags(all) => view.tags = all,
            Act::StickyPin(id, on) => {
                all.pin(id, on);
                view.tool = None;
            }
            Act::StickyList(id) => {
                let text = all.get(id).map_or(String::new(), |s| jotted::listed(&s.text, among));
                view.tool = None;
                all.write(id, &text);
                self.stickies_changed();
                return self.write_in(id);
            }
            Act::StickyTag(id) => {
                let had = all.get(id).map_or("", |s| s.text.trim_end());
                let last = had.lines().last().unwrap_or("");
                let text = if had.is_empty() { "#".into() } else { format!("{had}{}#", if last.starts_with('#') { " " } else { "\n" }) };
                view.tool = None;
                all.write(id, &text);
                self.stickies_changed();
                return self.write_in(id);
            }
            Act::StickyPicture(id, name) => {
                all.picture(id, &name, false);
            }
            Act::StickySee(name) => {
                let Some(path) = self.lending.lend_from_note(vault::own(), &name) else {
                    return self.say(tr("It is no longer there"), "");
                };
                util::thread("open", move || {
                    let _ = util::open(&path);
                });
            }
            Act::StickyOut(id, on) => {
                view.tool = None;
                self.tear(id, on);
            }
            Act::StickyLock(id, on) => {
                view.tool = None;
                if on && all.get(id).is_none_or(|s| s.blank()) {
                    // There is nothing to hide.
                } else if !on && view.open {
                    all.lock(id, false);
                } else {
                    self.who_is_there(if on { Behind::Lock(id) } else { Behind::Unlock(id) });
                }
            }
            Act::StickyRead => self.who_is_there(Behind::Read),
            Act::StickyCopy(id) => {
                let text = all.get(id).map_or(String::new(), |s| s.text.clone());
                view.tool = None;
                if !self.st.hidden(id) && self.copy(&text) {
                    self.say(tr("Copied"), "");
                }
            }
            _ => return,
        }
        if self.st.stickies != was {
            self.stickies_changed();
        } else {
            self.fill_stickies();
        }
    }
    /// Try a sound that was just chosen.
    fn hear(&self, name: &str) {
        if name == SILENT {
            sound::stop();
        } else {
            self.sound_of(name);
        }
    }
    pub fn note_sound(&mut self, id: u32, path: &str) {
        if self.st.stickies.sound(id, path) {
            self.stickies_changed();
        }
        self.hear(path);
    }

    /// A window of its own for that note, beside this one, or back among the others.
    fn tear(&mut self, id: u32, on: bool) {
        let n = self.st.stickies.all.iter().filter(|s| s.out && s.open()).count();
        if on && n >= WINDOWS {
            return self.say(tr("There are enough windows"), tr("Put one of the notes back first"));
        }
        let (v, label) = (vault::own(), kept::slip(id));
        let at = self.screens.first().and_then(|s| {
            let r = s.surface(crate::overlay::Slot::Sheet)?.rect;
            Some((s.m.x + ((r.x - 12.0) * s.scale) as i32, s.m.y + ((r.y + 40.0 * n as f32) * s.scale) as i32))
        });
        if on && !v.exists(&label) && at.is_some() {
            let mut place = self.left.clone();
            (place.at, place.folded, place.zoom, place.list, place.board) = (at, false, None, None, None);
            (place.small, place.wide) = (None, None);
            let _ = v.save(&label, &place);
        }
        self.st.stickies.tear(id, on);
        self.unsaved.stickies = true;
        self.save();
        if self.run.role == Role::Notes && !self.st.desk.running {
            self.start_slips();
        }
    }

    // What is locked.

    fn who_is_there(&self, what: Behind) {
        let (link, over, checking) = (self.link.clone(), self.handle().unwrap_or(0), self.run.hands_off);
        let why = tr("To read your locked notes");
        util::thread("hello", move || {
            let answer = match what {
                // Whoever locks something has to be able to open it.
                Behind::Lock(_) if hello::ready() => Answer::Yes,
                Behind::Lock(_) => Answer::Nobody,
                // Checks are nobody Windows knows.
                _ if checking => Answer::No,
                _ => hello::ask(over, why),
            };
            link.send(Msg::Known(what, answer));
        });
    }
    pub fn known(&mut self, what: Behind, answer: Answer) {
        match (what, answer) {
            (_, Answer::No) => return,
            (Behind::Lock(_), Answer::Nobody) => return self.say(tr("Windows Hello is not set up"), tr("Choose a PIN, a fingerprint or your face in the settings of Windows first")),
            (Behind::Lock(id), _) => {
                self.st.stickies.lock(id, true);
                self.st.desk.notes.open = false;
                self.stickies_changed();
            }
            (what, answer) => {
                self.st.desk.notes.open = true;
                self.look_again();
                if let Behind::Unlock(id) = what {
                    self.st.stickies.lock(id, false);
                    self.stickies_changed();
                }
                if answer == Answer::Nobody {
                    self.say(tr("Windows Hello is not set up any more"), tr("Nobody can be asked, so your locked notes are open"));
                }
            }
        }
        self.fill_stickies();
    }
    /// Somebody is at it, so what is open stays open for a while.
    pub fn look_again(&mut self) {
        if self.st.desk.notes.open {
            self.later(Tick::Relock, OPEN);
        }
    }
    pub fn hide_locked(&mut self) {
        if std::mem::take(&mut self.st.desk.notes.open) {
            self.cancel(Tick::Relock);
            if matches!(self.st.field, Some(Field::Sticky(id) | Field::StickyTime(id)) if self.st.hidden(id)) {
                self.set_field(None);
            }
            self.st.desk.notes.tool = None;
            self.fill_stickies();
        }
    }

    // Pictures, and whatever is dropped.

    /// Files with pictures in them, for that note.
    pub fn pictures_on(&mut self, id: u32, files: Vec<String>) {
        self.keep_pictures(id, files.len(), move |i| pictures::for_note(&files[i]));
    }
    /// So many pictures, each read when it is its turn.
    fn keep_pictures(&mut self, id: u32, all: usize, read: impl Fn(usize) -> Option<Pixels> + Send + 'static) {
        let room = PICTURES.saturating_sub(self.st.stickies.get(id).map_or(0, |s| s.pics.len()));
        if room == 0 {
            return self.say(tr("There is no room for more pictures"), "");
        }
        let link = self.link.clone();
        util::thread("picture", move || {
            let (names, left, bad) = up_to(room, all, |i| pictures::keep_on_note(vault::own(), &read(i)?));
            link.send(Msg::Pinned { id, names, left, bad });
        });
    }
    /// `left`: so many had no room, and `bad`: so many were none.
    pub fn pinned_on(&mut self, id: u32, names: Vec<String>, mut left: usize, bad: usize) {
        for n in &names {
            self.st.stickies.picture(id, n, true);
            // Others may have come in the meantime.
            left += self.st.stickies.get(id).is_some_and(|s| !s.pics.contains(n)) as usize;
        }
        let out = |n: usize| tr("Left out: {}").replace("{}", &n.to_string());
        if left > 0 {
            self.say(&out(left), tr("There is no room for more pictures"));
        } else if names.is_empty() {
            return self.say(tr("That did not work"), tr("This is no picture"));
        } else if bad > 0 {
            self.say(&out(bad), tr("This is no picture"));
        }
        self.st.desk.notes.tool = None;
        self.stickies_changed();
    }
    /// What was copied goes on that note, if it is more than a text. `false`: it is not.
    pub fn paste_on_note(&mut self, id: u32, clip: &Clip) -> bool {
        match clip.clone() {
            Clip::Image(p) => self.keep_pictures(id, 1, move |_| Some(p.clone())),
            Clip::Png(b) => self.keep_pictures(id, 1, move |_| image::decode(&b, 0).ok()),
            Clip::Files(f) => self.files_on(id, f),
            Clip::Text(_) | Clip::Styled(..) | Clip::Long => return false,
        }
        true
    }
    fn files_on(&mut self, id: u32, files: Vec<String>) {
        let (pics, others) = sorted(files);
        if !others.is_empty() {
            let text = self.st.stickies.get(id).map_or(String::new(), |s| longer(&s.text, &others.join("\n")));
            self.rewrite(id, &text, Some(usize::MAX));
        }
        if !pics.is_empty() {
            self.pictures_on(id, pics);
        }
    }
    /// The note at that point of the window.
    pub fn note_at(&self, n: usize, x: f32, y: f32) -> Option<u32> {
        let (slot, place) = self.screens.get(n)?.hit(&self.st, x, y)?;
        self.screens[n].spot(slot, place?)?.0.act.note()
    }
    /// Files or a text from another program: on the note under the pointer, or on a new one.
    pub fn dropped_on_notes(&mut self, files: Vec<String>, text: Option<String>) {
        let (sx, sy) = self.last;
        let at = self.screens.first().map(|s| s.desktop_point(sx, sy));
        let on = at.and_then(|(x, y)| self.note_at(0, x, y)).or(self.st.desk.slip);
        let on = on.filter(|id| self.st.stickies.get(*id).is_some_and(|s| s.open()));
        if on.is_some_and(|id| self.st.hidden(id)) {
            return;
        }
        let id = match on {
            Some(id) => id,
            None => {
                self.sync_notes();
                let Some(id) = self.st.stickies.add(util::local_now(), None) else {
                    return self.say(tr("There is no room for more notes"), tr("Complete some of them, or throw them away"));
                };
                (self.st.desk.notes.tab, self.st.desk.notes.tag) = (NoteTab::Now, None);
                self.stickies_changed();
                id
            }
        };
        if !files.is_empty() {
            self.files_on(id, files);
        } else if let Some(t) = text {
            let text = self.st.stickies.get(id).map_or(String::new(), |s| longer(&s.text, t.trim()));
            if edit::lines(&text).chars().count() > edit::LONGEST {
                self.say(tr("Not all of it has room on a note"), "");
            }
            self.rewrite(id, &text, Some(usize::MAX));
        }
    }
    /// It was dragged onto another one, and takes its place.
    pub fn put_note(&mut self, id: u32, on: u32) {
        let order = crate::views::stickies::order(&self.st);
        if let Some(before) = lands(&order, id, on) {
            self.st.stickies.place(id, before);
            self.stickies_changed();
        }
    }

    // To another computer and back.

    pub fn notes_out(&mut self, path: &str) {
        if !self.sync_notes() {
            return self.say(tr("That did not work"), tr("Some of your data cannot be read right now"));
        }
        let (all, open) = (&self.st.stickies.all, self.st.desk.notes.open);
        let notes: Vec<Sticky> = all.iter().filter(|s| !s.blank() && (open || !s.locked)).cloned().collect();
        let left = all.iter().any(|s| s.locked && !open);
        let (link, path) = (self.link.clone(), path.to_string());
        util::thread("notes", move || {
            // The words need some room too.
            let (p, out) = Parcel::new(notes, parcel::LARGEST / 4 * 3, pictures::on_note);
            // Half a file is worse than none.
            let half = format!("{path}.part");
            let done = std::fs::write(&half, p.text()).and_then(|_| std::fs::rename(&half, &path));
            if done.is_err() {
                let _ = std::fs::remove_file(&half);
            }
            link.send(Msg::NotesOut(done.map(|_| (left, out)).map_err(|e| e.to_string())));
        });
    }
    /// They are in the file. `left`: without the locked ones, and `out`: without so many pictures.
    pub fn notes_are_out(&mut self, done: Result<(bool, usize), String>) {
        match done {
            Ok((left, out)) => {
                let mut said = vec![];
                said.extend((out > 0).then(|| tr("Without {} pictures: the file would be too large").replace("{}", &out.to_string())));
                said.extend(left.then(|| tr("Without the locked ones. Open those first to take them along").to_string()));
                said.extend(said.is_empty().then(|| tr("Whoever has the file can read them").to_string()));
                self.say(tr("Your notes are saved"), &said.join(". "));
            }
            Err(e) => self.say(tr("That did not work"), &e),
        }
    }
    pub fn notes_in(&mut self, path: &str) {
        let (link, path) = (self.link.clone(), path.to_string());
        util::thread("notes", move || {
            let read = match std::fs::metadata(&path) {
                Ok(m) if m.len() as usize > parcel::LARGEST => Err(tr("This file is too large")),
                _ => std::fs::read_to_string(&path).ok().and_then(|t| Parcel::read(&t)).ok_or(tr("There are no notes in this file")),
            };
            link.send(Msg::NotesIn(read.map(|p| p.unpack(|b| pictures::keep_again(vault::own(), &b))).map_err(String::from)));
        });
    }
    pub fn notes_are_in(&mut self, read: Result<Vec<Sticky>, String>) {
        let new = match read {
            Ok(n) => n,
            Err(e) => return self.say(tr("That did not work"), &e),
        };
        if !self.sync_notes() {
            return self.say(tr("That did not work"), tr("Some of your data cannot be read right now"));
        }
        let n = self.st.stickies.take_in(new);
        self.stickies_changed();
        self.save();
        let mut said = vec![tr("New: {}").replace("{}", &n.new.to_string())];
        said.extend((n.twice > 0).then(|| tr("In two versions, as they were changed: {}").replace("{}", &n.twice.to_string())));
        said.extend((n.left > 0).then(|| tr("There is no room for more notes").to_string()));
        self.say(tr("Your notes are here"), &said.join(". "));
    }
}

/// Dragged onto another one it takes its place, so it comes before that or after it. The inner `None`: it is the last one.
fn lands(order: &[u32], id: u32, on: u32) -> Option<Option<u32>> {
    let place = |id: u32| order.iter().position(|o| *o == id);
    let (from, to) = (place(id)?, place(on)?);
    match from.cmp(&to) {
        std::cmp::Ordering::Less => Some(order.get(to + 1).copied()),
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Greater => Some(Some(on)),
    }
}
/// So many letters before the caret go, and that comes in for them.
fn put(t: &mut TextBox, gone: usize, new: &str) {
    let at = t.caret;
    t.place(at - gone, false);
    t.place(at, true);
    t.insert(new);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn day() -> Date {
        Date::new(2026, 12, 31)
    }
    #[test]
    fn it_says_its_first_line_and_the_time() {
        let _english = crate::render::english();
        let mut st = crate::render::demo(true, None, None);
        st.now = day().at(600);
        let of = |text: &str, locked| Sticky { text: text.into(), locked, ..Default::default() };
        assert_eq!(said(&st, &of("\n  ☐ Call Nora \nabout the boat", false), st.now), ("Call Nora".into(), "10:00".into()));
        // It was missed while the computer was off.
        assert_eq!(said(&st, &of("", false), st.now - 86_400), ("Sticky note".into(), "Wednesday, December 30, 10:00".into()));
        assert_eq!(said(&st, &of("The code is 1234", true), st.now).0, "Locked note");
    }
    #[test]
    fn the_morning_tells_what_there_is_for_the_day() {
        let _english = crate::render::english();
        let mut st = crate::render::demo(true, None, None);
        (st.now, st.stickies) = (day().at(480), Stickies::default());
        assert_eq!(today(&st), None);
        let mut add = |text: &str, on: Option<Date>, rings: Option<i64>| {
            let id = st.stickies.add(1, on).unwrap();
            st.stickies.write(id, text);
            st.stickies.ring_at(id, rings);
            id
        };
        add("Books to read", None, None);
        add("Later", Some(day().add(1)), None);
        add("Boat", Some(day()), None);
        add("Call Nora", None, Some(day().at(570)));
        let code = add("The code is 1234", Some(day()), None);
        st.stickies.lock(code, true);
        assert_eq!(today(&st).unwrap(), "9:30 Call Nora · Locked note · Boat");
        for n in 0..3 {
            let id = st.stickies.add(1, Some(day())).unwrap();
            st.stickies.write(id, &n.to_string());
        }
        assert_eq!(today(&st).unwrap(), "9:30 Call Nora · 2 · 1 · 0 · +2");
        // What was not done yesterday comes after what is for today.
        st.stickies = Stickies::default();
        for (text, on) in [("Bank", day().add(-1)), ("Boat", day())] {
            let id = st.stickies.add(1, Some(on)).unwrap();
            st.stickies.write(id, text);
        }
        assert_eq!(today(&st).unwrap(), "Boat · Bank");
    }
    #[test]
    fn a_note_has_a_window_only_while_it_is_there() {
        let mut s = Sticky { text: "a".into(), out: true, ..Default::default() };
        assert!(has_window(&s, day()));
        s.day = Some(day().add(1));
        assert!(!has_window(&s, day()) && has_window(&s, day().add(1)));
        s.done = Some(5);
        assert!(!has_window(&s, day().add(1)));
    }
    #[test]
    fn what_is_dropped_is_a_picture_or_a_line() {
        let (pics, others) = sorted(["C:\\a.PNG", "C:\\b c.docx", "D:\\x.jpeg", "D:\\folder"].map(String::from).into());
        assert_eq!((pics, others.clone()), (vec!["C:\\a.PNG".to_string(), "D:\\x.jpeg".into()], vec!["C:\\b c.docx".to_string(), "D:\\folder".into()]));
        assert_eq!(longer("Plan\n", &others.join("\n")), "Plan\nC:\\b c.docx\nD:\\folder");
        assert_eq!(longer("", "x"), "x");
    }
    #[test]
    fn as_many_pictures_come_as_there_is_room_for() {
        let of = |i: usize| (i % 3 != 1).then(|| if i < 9 { i.to_string() } else { "0".into() });
        assert_eq!(up_to(6, 4, of), (vec!["0".into(), "2".into(), "3".into()], 0, 1));
        assert_eq!(up_to(3, 10, of), (vec!["0".into(), "2".into(), "3".into()], 6, 1));
        assert_eq!(up_to(6, 2, |_| None), (vec![], 0, 2));
        assert_eq!(up_to(9, 12, of).0.len(), 6, "the same one twice is one");
    }
    #[test]
    fn a_dragged_note_takes_the_place_of_the_other() {
        let mut all = Stickies::default();
        let mut add = |n: i64| {
            let id = all.add(n, None).unwrap();
            all.write(id, "x");
            id
        };
        let ids: Vec<u32> = {
            let mut v: Vec<u32> = (0..4).map(&mut add).collect();
            v.reverse();
            v
        };
        let order = |s: &Stickies| s.now(day()).iter().map(|s| s.id).collect::<Vec<_>>();
        assert_eq!(order(&all), ids);
        for from in 0..4 {
            for to in 0..4 {
                let mut s = all.clone();
                if let Some(before) = lands(&ids, ids[from], ids[to]) {
                    s.place(ids[from], before);
                }
                assert_eq!(order(&s).iter().position(|i| *i == ids[from]), Some(to), "{from} on {to}");
            }
        }
        assert_eq!(lands(&ids, 99, ids[0]), None);
    }
    /// Only what is on the screen anyway can be found, and what is locked is not even counted.
    #[test]
    fn the_search_and_the_calendar_have_them() {
        let _english = crate::render::english();
        let mut st = crate::render::demo(true, None, None);
        let today = st.today();
        let id = st.stickies.add(1, Some(today)).unwrap();
        st.stickies.write(id, "Zebra crossing\nbring paint");
        let found = |st: &State, q: &str| crate::search::results(st, q).iter().any(|h| h.act == Act::StickyGo(id));
        assert!(found(&st, "zebra") && found(&st, "paint") && !found(&st, "giraffe"));
        let entry = |st: &State, d: Date| st.agenda(d).into_iter().find(|e| e.note == Some(id)).map(|e| (e.title, e.start, e.end));
        assert_eq!(entry(&st, today), Some(("Zebra crossing".into(), today.at(0), today.add(1).at(0))));
        assert_eq!(entry(&st, today.add(1)), None);
        st.stickies.ring_at(id, Some(today.at(1000)));
        st.stickies.repeat(id, Every::Day);
        assert_eq!(entry(&st, today.add(3)).map(|e| e.1), Some(today.add(3).at(1000)));
        // Put off until later, and with an alarm on the day before.
        st.stickies.snooze(id, today.at(1200));
        assert_eq!(entry(&st, today).map(|e| e.1), Some(today.at(1200)));
        st.stickies.repeat(id, Every::Never);
        st.stickies.plan(id, Some(today.add(2)));
        st.stickies.ring_at(id, Some(today.add(1).at(1000)));
        assert_eq!([1, 2].map(|n| entry(&st, today.add(n)).map(|e| e.1)), [Some(today.add(1).at(1000)), Some(today.add(2).at(0))]);
        st.stickies.plan(id, Some(today));
        st.stickies.lock(id, true);
        assert!(!found(&st, "zebra") && !found(&st, "paint"));
        assert_eq!(entry(&st, today).unwrap().0, "Locked note");
    }
    #[test]
    fn a_list_goes_on_while_it_is_written() {
        let mut t = TextBox::many("☐ milk");
        let (gone, new) = jotted::enter(&t.text, t.caret);
        put(&mut t, gone, &new);
        assert_eq!((t.text.as_str(), t.caret), ("☐ milk\n☐ ", 9));
        let (gone, new) = jotted::enter(&t.text, t.caret);
        put(&mut t, gone, &new);
        assert_eq!((t.text.as_str(), t.caret), ("☐ milk\n", 7));
    }
}
