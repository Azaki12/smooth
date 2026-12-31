//! Sticky notes: a text each, how it looks, the day it is for, when it rings, and when it was completed.
use crate::date::{Date, DAY};
use serde::{Deserialize, Serialize};

pub const COLOURS: [u32; 10] = [0xf2c14e, 0x6fbf73, 0x5b9bf3, 0xa97bf0, 0xec6fa6, 0x9aa3b2, 0xf0955a, 0xe87272, 0x48bdb3, 0xf3efe4];
/// New notes take turns among the first ones.
const TURNS: u8 = 6;
/// Nobody finds anything among more.
pub const MOST: usize = 60;
/// So many completed ones are kept. Beyond that the one completed first goes.
pub const KEPT: usize = 500;

/// Choices that are kept as words, so another order or a new one changes nothing.
macro_rules! choice {
    ($(#[$doc:meta])* $name:ident: $($one:ident),+) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "lowercase")]
        pub enum $name {
            #[default]
            $($one),+
        }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$one),+];
        }
    };
}
choice! {
    /// What it is written with.
    Hand: Plain, Script, Pen, Book, Typed
}
choice! {
    Size: Normal, Small, Large, Huge
}
choice! {
    /// What it is written on.
    Paper: Glass, Solid, Lined, Squared
}
impl Hand {
    /// Typefaces that come with Windows. Empty: the one of everything else.
    pub fn family(self) -> &'static str {
        match self {
            Hand::Plain => "",
            Hand::Script => "Segoe Print",
            Hand::Pen => "Ink Free",
            Hand::Book => "Georgia",
            Hand::Typed => "Consolas",
        }
    }
}
impl Size {
    pub const RISING: [Size; 4] = [Size::Small, Size::Normal, Size::Large, Size::Huge];
    pub fn points(self) -> f32 {
        match self {
            Size::Small => 12.0,
            Size::Normal => 14.0,
            Size::Large => 17.0,
            Size::Huge => 22.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub hand: Hand,
    pub size: Size,
    pub bold: bool,
    pub paper: Paper,
}
impl Look {
    pub fn weight(&self) -> u16 {
        if self.bold {
            700
        } else {
            400
        }
    }
}

/// All moments are seconds in local time, like those of the calendar.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sticky {
    pub id: u32,
    pub text: String,
    pub colour: u8,
    pub look: Look,
    /// When it was begun. 0: before that was written down.
    pub made: i64,
    /// It is shown from this day on.
    pub day: Option<Date>,
    /// When it rings, as long as it is not completed.
    pub alarm: Option<i64>,
    pub done: Option<i64>,
}
impl Sticky {
    pub fn open(&self) -> bool {
        self.done.is_none()
    }
    /// To be seen among the others today.
    pub fn now(&self, today: Date) -> bool {
        self.open() && self.day.is_none_or(|d| d <= today)
    }
    /// The day it belongs to: the one it is for, or the one it was written on.
    pub fn of(&self) -> Option<Date> {
        self.day.or((self.made > 0).then(|| Date::of(self.made)))
    }
}

/// Which notes of the past and the future.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Which {
    #[default]
    All,
    Open,
    Done,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stickies {
    /// The newest one first.
    pub all: Vec<Sticky>,
    /// The last one that was thrown away, and where it was. It is not written down.
    #[serde(skip)]
    thrown: Option<(usize, Sticky)>,
}

impl Stickies {
    pub fn get(&self, id: u32) -> Option<&Sticky> {
        self.all.iter().find(|s| s.id == id)
    }
    fn change(&mut self, id: u32, f: impl FnOnce(&mut Sticky)) -> bool {
        let Some(s) = self.all.iter_mut().find(|s| s.id == id) else { return false };
        let was = s.clone();
        f(s);
        *s != was
    }
    /// What is there to do today.
    pub fn now(&self, today: Date) -> impl Iterator<Item = &Sticky> {
        self.all.iter().filter(move |s| s.now(today))
    }
    /// What waits for its day, the next one first.
    pub fn planned(&self, today: Date) -> Vec<&Sticky> {
        let mut v: Vec<_> = self.all.iter().filter(|s| s.open() && !s.now(today)).collect();
        v.sort_by_key(|s| s.day);
        v
    }
    /// All there ever were, the last day first, and what nobody knows the day of at the end. `find`: only with all of these words.
    pub fn history(&self, which: Which, find: &str) -> Vec<&Sticky> {
        let words: Vec<String> = find.split_whitespace().map(str::to_lowercase).collect();
        let fits = |s: &&Sticky| {
            let low = s.text.to_lowercase();
            !low.trim().is_empty() && words.iter().all(|w| low.contains(w)) && (which == Which::All || s.open() == (which == Which::Open))
        };
        let mut v: Vec<_> = self.all.iter().filter(fits).collect();
        v.sort_by_key(|s| std::cmp::Reverse(s.of()));
        v
    }
    /// A new one, unless there is an empty one already. It has another colour than the one before it, and looks the same otherwise.
    pub fn add(&mut self, now: i64, day: Option<Date>) -> Option<u32> {
        if let Some(s) = self.all.iter_mut().find(|s| s.open() && s.text.trim().is_empty()) {
            (s.made, s.day) = (now, day);
            return Some(s.id);
        }
        if self.all.iter().filter(|s| s.open()).count() >= MOST {
            return None;
        }
        let id = self.all.iter().map(|s| s.id).chain(self.thrown.iter().map(|t| t.1.id)).max().unwrap_or(0) + 1;
        let last = self.all.iter().max_by_key(|s| s.id);
        let colour = last.map_or(0, |s| (s.colour + 1) % TURNS);
        let look = last.map_or(Look::default(), |s| s.look);
        self.all.insert(0, Sticky { id, colour, look, made: now, day, ..Default::default() });
        Some(id)
    }
    pub fn write(&mut self, id: u32, text: &str) -> bool {
        self.change(id, |s| s.text = text.into())
    }
    pub fn recolour(&mut self, id: u32, colour: u8) -> bool {
        self.change(id, |s| s.colour = colour % COLOURS.len() as u8)
    }
    pub fn restyle(&mut self, id: u32, look: Look) -> bool {
        self.change(id, |s| s.look = look)
    }
    pub fn plan(&mut self, id: u32, day: Option<Date>) -> bool {
        self.change(id, |s| s.day = day)
    }
    pub fn ring_at(&mut self, id: u32, when: Option<i64>) -> bool {
        self.change(id, |s| s.alarm = when.filter(|_| s.open()))
    }
    /// It is done, and rings no more. Or it was not, after all, and is there again today.
    pub fn complete(&mut self, id: u32, on: bool, now: i64) -> bool {
        let new = self.change(id, |s| {
            if on && s.open() {
                (s.done, s.alarm) = (Some(now), None);
            } else if !on {
                s.done = None;
            }
        });
        while self.all.iter().filter(|s| !s.open()).count() > KEPT {
            let first = self.all.iter().enumerate().filter(|s| !s.1.open()).min_by_key(|s| s.1.done).map(|s| s.0);
            first.map(|i| self.all.remove(i));
        }
        new
    }
    /// Those whose time has come, the one that waits longest first.
    pub fn due(&self, now: i64) -> Vec<&Sticky> {
        let mut v: Vec<_> = self.all.iter().filter(|s| s.open() && s.alarm.is_some_and(|a| a <= now)).collect();
        v.sort_by_key(|s| s.alarm);
        v
    }
    /// It can be put back as long as nothing else is thrown away. Nobody misses an empty one.
    pub fn throw(&mut self, id: u32) {
        if let Some(at) = self.all.iter().position(|s| s.id == id) {
            let s = self.all.remove(at);
            if !s.text.trim().is_empty() {
                self.thrown = Some((at, s));
            }
        }
    }
    pub fn can_put_back(&self) -> bool {
        self.thrown.is_some()
    }
    pub fn put_back(&mut self) -> Option<u32> {
        let (at, s) = self.thrown.take()?;
        let id = s.id;
        self.all.insert(at.min(self.all.len()), s);
        Some(id)
    }
    /// What was on the disk all along, while these were written.
    pub fn after(&mut self, old: Stickies) {
        let mut next = self.all.iter().chain(&old.all).map(|s| s.id).max().unwrap_or(0);
        for s in &mut self.all {
            next += 1;
            s.id = next;
        }
        self.all.retain(|s| !s.text.trim().is_empty());
        self.all.extend(old.all);
    }
    /// Two programs may have written them, or somebody by hand.
    pub fn repair(&mut self) {
        let mut seen = std::collections::HashSet::new();
        for s in &mut self.all {
            s.colour %= COLOURS.len() as u8;
            while !seen.insert(s.id) {
                s.id = s.id.wrapping_add(1);
            }
        }
    }
}

/// The moment somebody means by a day and a time of it, which is never over: earlier today is the next quarter of an hour.
pub fn moment(day: Date, minutes: i64, now: i64) -> i64 {
    let at = day.at(minutes);
    if at > now {
        at
    } else {
        soon(now)
    }
}
/// The next quarter of an hour that is not about to begin.
fn soon(now: i64) -> i64 {
    const QUARTER: i64 = 15 * 60;
    (now + 5 * 60).div_euclid(QUARTER) * QUARTER + QUARTER
}
/// When a note rings that is only given a day: at the time it had, at nine in the morning, or today at the next full hour.
pub fn on_day(day: Date, had: Option<i64>, now: i64) -> i64 {
    match had {
        Some(a) => moment(day, a.rem_euclid(DAY) / 60, now),
        None if day <= Date::of(now) => (now.div_euclid(3600) + 1) * 3600,
        None => day.at(9 * 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DAY1: Date = Date { y: 2026, m: 12, d: 31 };
    fn with(texts: &[&str]) -> (Stickies, Vec<u32>) {
        let mut s = Stickies::default();
        let ids = texts
            .iter()
            .map(|t| {
                let id = s.add(DAY1.at(600), None).unwrap();
                s.write(id, t);
                id
            })
            .collect();
        (s, ids)
    }
    #[test]
    fn they_come_and_go_and_come_back() {
        let mut s = Stickies::default();
        let a = s.add(1, None).unwrap();
        assert_eq!(s.add(1, None), Some(a), "one empty note is enough");
        assert!(s.write(a, "milk") && !s.write(a, "milk") && !s.write(99, "x"));
        let b = s.add(1, None).unwrap();
        assert_ne!(s.get(a).unwrap().colour, s.get(b).unwrap().colour);
        s.throw(b);
        assert!(!s.can_put_back(), "it was empty");
        s.throw(a);
        assert!(s.all.is_empty() && s.can_put_back());
        let c = s.add(1, None).unwrap();
        assert_ne!(a, c, "that number is still taken");
        s.write(c, "eggs");
        assert_eq!(s.put_back(), Some(a));
        assert_eq!((s.all[0].text.as_str(), s.can_put_back()), ("milk", false));
        assert!(s.recolour(a, 9) && s.recolour(a, 13));
        assert_eq!(s.get(a).unwrap().colour, 3);
        for n in 0..2 * MOST {
            s.add(1, None).map(|id| s.write(id, &n.to_string()));
        }
        assert_eq!((s.all.len(), s.add(1, None)), (MOST, None));
        s.complete(a, true, 5);
        assert!(s.add(1, None).is_some(), "what is completed takes no room");
    }
    #[test]
    fn nothing_is_lost_when_they_are_read_late_or_written_twice() {
        let (old, _) = with(&["old"]);
        let (mut new, _) = with(&["new"]);
        new.after(old.clone());
        assert_eq!(new.all.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["new", "old"]);
        assert_ne!(new.all[0].id, new.all[1].id);
        let mut twice = Stickies { all: vec![old.all[0].clone(), Sticky { colour: 200, ..old.all[0].clone() }], thrown: None };
        twice.repair();
        assert!(twice.all[0].id != twice.all[1].id && (twice.all[1].colour as usize) < COLOURS.len());
        let look = Look { hand: Hand::Pen, size: Size::Huge, bold: true, paper: Paper::Lined };
        let id = new.all[0].id;
        assert!(new.restyle(id, look) && new.plan(id, Some(DAY1)) && new.ring_at(id, Some(77)));
        let kept: Stickies = serde_json::from_str(&serde_json::to_string(&new).unwrap()).unwrap();
        assert_eq!(kept, new);
    }
    /// Those of versions before 0.16 have a text and a colour, and nobody knows when they were written.
    #[test]
    fn older_notes_are_read() {
        let s: Stickies = serde_json::from_str(r#"{"all":[{"id":3,"text":"Send mail","colour":1}]}"#).unwrap();
        assert!(s.all[0].now(DAY1) && s.all[0].of().is_none() && s.all[0].look == Look::default());
        assert_eq!(s.history(Which::All, "").len(), 1);
    }
    #[test]
    fn a_note_for_a_day_waits_for_it() {
        let (mut s, ids) = with(&["now", "in two days", "tomorrow"]);
        s.plan(ids[1], Some(DAY1.add(2)));
        s.plan(ids[2], Some(DAY1.add(1)));
        let now = |s: &Stickies, d| s.now(d).map(|x| x.id).collect::<Vec<_>>();
        assert_eq!(now(&s, DAY1), [ids[0]]);
        assert_eq!(s.planned(DAY1).iter().map(|x| x.id).collect::<Vec<_>>(), [ids[2], ids[1]]);
        assert_eq!(now(&s, DAY1.add(1)), [ids[2], ids[0]]);
        // One that was not completed on its day is still there.
        assert_eq!((now(&s, DAY1.add(9)).len(), s.planned(DAY1.add(9)).len()), (3, 0));
        // The empty note that is already there is taken for the day that is asked for.
        let e = s.add(1, None);
        assert_eq!(s.add(1, Some(DAY1.add(5))), e);
        assert_eq!(s.get(e.unwrap()).unwrap().day, Some(DAY1.add(5)));
    }
    #[test]
    fn what_is_completed_is_found_again() {
        let (mut s, ids) = with(&["Milk and bread", "Call Nora", "Bread knife"]);
        s.ring_at(ids[1], Some(50));
        assert!(s.complete(ids[1], true, 1000) && !s.complete(ids[1], true, 2000));
        let x = s.get(ids[1]).unwrap();
        assert_eq!((x.done, x.alarm), (Some(1000), None));
        assert!(!s.ring_at(ids[1], Some(60)), "it is done");
        s.plan(ids[2], Some(DAY1.add(3)));
        let got = |w, f: &str| s.history(w, f).iter().map(|x| x.id).collect::<Vec<_>>();
        assert_eq!(got(Which::All, ""), [ids[2], ids[1], ids[0]], "the last day first");
        assert_eq!((got(Which::Done, ""), got(Which::Open, "")), (vec![ids[1]], vec![ids[2], ids[0]]));
        assert_eq!((got(Which::All, "BREAD"), got(Which::All, "bread milk")), (vec![ids[2], ids[0]], vec![ids[0]]));
        assert!(s.complete(ids[1], false, 0) && s.get(ids[1]).unwrap().now(DAY1));
    }
    #[test]
    fn the_first_completed_ones_go_when_there_are_too_many() {
        let mut s = Stickies::default();
        for n in 0..KEPT as i64 + 3 {
            let id = s.add(1, None).unwrap();
            s.write(id, "x");
            s.complete(id, true, 10_000 - n);
        }
        assert_eq!(s.all.len(), KEPT);
        assert!(s.all.iter().all(|x| x.done.unwrap() > 10_000 - KEPT as i64));
    }
    #[test]
    fn only_a_note_that_is_open_rings() {
        let (mut s, ids) = with(&["a", "b", "c"]);
        s.ring_at(ids[0], Some(200));
        s.ring_at(ids[1], Some(100));
        s.ring_at(ids[2], Some(300));
        assert_eq!(s.due(250).iter().map(|x| x.id).collect::<Vec<_>>(), [ids[1], ids[0]]);
        s.complete(ids[1], true, 1);
        assert_eq!(s.due(250).len(), 1);
        s.ring_at(ids[0], None);
        assert!(s.due(299).is_empty() && s.due(300).len() == 1);
    }
    #[test]
    fn an_alarm_is_never_set_for_what_is_over() {
        let now = DAY1.at(10 * 60 + 8);
        assert_eq!(on_day(DAY1, None, now), DAY1.at(11 * 60));
        assert_eq!(on_day(DAY1.add(1), None, now), DAY1.at(24 * 60 + 9 * 60));
        assert_eq!(on_day(DAY1.add(1), Some(DAY1.at(15 * 60 + 30)), now), DAY1.add(1).at(15 * 60 + 30));
        assert_eq!(moment(DAY1, 9 * 60, now), DAY1.at(10 * 60 + 15));
        for m in 0..1440 {
            assert!(moment(DAY1, 0, DAY1.at(m)) > DAY1.at(m) + 60 && on_day(DAY1, None, DAY1.at(m)) > DAY1.at(m));
        }
    }
}
