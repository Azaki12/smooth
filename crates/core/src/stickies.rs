//! Sticky notes: a text each, how it looks, the day it is for, when it rings, how often it comes again, and when it was completed.
//! What is in the text itself, such as boxes to tick, tags and links, is in `jotted`.
use crate::date::{minutes, Date, DAY};
use crate::jotted;
use crate::search::folded;
use serde::{Deserialize, Serialize};

pub const COLOURS: [u32; 10] = [0xf2c14e, 0x6fbf73, 0x5b9bf3, 0xa97bf0, 0xec6fa6, 0x9aa3b2, 0xf0955a, 0xe87272, 0x48bdb3, 0xf3efe4];
/// New notes take turns among the first ones.
const TURNS: u8 = 6;
/// Nobody finds anything among more.
pub const MOST: usize = 100;
/// So many completed ones are kept. Beyond that the one completed first goes.
pub const KEPT: usize = 500;
/// So many pictures fit on one.
pub const PICTURES: usize = 6;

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
choice! {
    /// How often it comes again.
    Every: Never, Day, Weekdays, Week, Month, Year
}
impl Every {
    /// The first time after that day, counted from the first one: the 31st stays the last day of a shorter month, and is the 31st again.
    pub fn next(self, since: Date, after: Date) -> Option<Date> {
        let months = |step: i32| {
            let gone = (after.y - since.y) * 12 + after.m as i32 - since.m as i32;
            (gone / step - 1..).map(|n| since.add_months(n.max(0) * step)).find(|d| *d > after)
        };
        match self {
            Every::Never => None,
            _ if since > after => Some(since),
            Every::Day => Some(after.add(1)),
            Every::Weekdays => (1..4).map(|n| after.add(n)).find(|d| *d == d.week_start(true) || d.days() - d.week_start(true).days() < 5),
            Every::Week => Some(after.add(7 - (after.days() - since.days()) % 7)),
            Every::Month => months(1),
            Every::Year => months(12),
        }
    }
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
    /// It was asked to ring again at this moment instead.
    pub later: Option<i64>,
    pub done: Option<i64>,
    pub every: Every,
    /// The first day of those it comes on. Nothing: the one it is on now.
    pub since: Option<Date>,
    /// What it rings with: nothing for the usual, the name of a sound of Windows, or a file.
    pub sound: String,
    /// Before all others.
    pub pinned: bool,
    /// In a window of its own.
    pub out: bool,
    /// Only for whom Windows recognises.
    pub locked: bool,
    /// The names of the pictures on it.
    pub pics: Vec<String>,
}
impl Sticky {
    pub fn open(&self) -> bool {
        self.done.is_none()
    }
    /// Nobody would miss it.
    pub fn blank(&self) -> bool {
        self.pics.is_empty() && self.text.chars().all(|c| c.is_whitespace() || c == jotted::OPEN)
    }
    /// When it is heard next.
    pub fn rings(&self) -> Option<i64> {
        self.later.or(self.alarm).filter(|_| self.open())
    }
    /// The day it is on now, out of those it comes on.
    fn current(&self, now: i64) -> Date {
        self.day.or(self.alarm.map(Date::of)).unwrap_or(Date::of(now))
    }
    /// Whether it has something to do with that day.
    pub fn falls_on(&self, day: Date) -> bool {
        let own = self.day == Some(day) || self.rings().is_some_and(|a| Date::of(a) == day);
        let again = || {
            let now = self.day.or(self.alarm.map(Date::of));
            now.is_some_and(|n| n < day && self.every.next(self.since.unwrap_or(n), day.add(-1)) == Some(day))
        };
        self.open() && (own || again())
    }
    /// The first line of it with something on it, as it is read out.
    pub fn title(&self) -> &str {
        self.text.lines().map(jotted::plain).find(|l| !l.is_empty()).unwrap_or("")
    }
    /// What this program has changed since `base`, and for the rest what is on the disk.
    fn merge(&mut self, base: &Sticky, disk: Sticky) {
        // A field that is forgotten here does not compile.
        let Sticky { id: _, text, colour, look, made, day, alarm, later, done, every, since, sound, pinned, out, locked, pics } = disk;
        macro_rules! each {
            ($($f:ident),+) => { $(if self.$f == base.$f { self.$f = $f; })+ };
        }
        each!(text, colour, look, made, day, alarm, later, done, every, since, sound, pinned, out, locked, pics);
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
    /// The last morning they were told about.
    pub told: Option<Date>,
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
    /// What is there to do today, the pinned ones first.
    pub fn now(&self, today: Date) -> Vec<&Sticky> {
        let mut v: Vec<_> = self.all.iter().filter(|s| s.now(today)).collect();
        v.sort_by_key(|s| !s.pinned);
        v
    }
    /// What waits for its day, the next one first.
    pub fn planned(&self, today: Date) -> Vec<&Sticky> {
        let mut v: Vec<_> = self.all.iter().filter(|s| s.open() && !s.now(today)).collect();
        v.sort_by_key(|s| s.day);
        v
    }
    /// What belongs to a day, by the time it rings.
    pub fn on(&self, day: Date) -> Vec<&Sticky> {
        let mut v: Vec<_> = self.all.iter().filter(|s| !s.blank() && s.falls_on(day)).collect();
        v.sort_by_key(|s| s.rings().map_or(i64::MAX, |a| a.rem_euclid(DAY)));
        v
    }
    /// All there ever were, the last day first, and what nobody knows the day of at the end. `find`: only with all of these words.
    /// `open`: whether somebody may see what is locked.
    pub fn history(&self, which: Which, find: &str, open: bool) -> Vec<&Sticky> {
        let words: Vec<String> = find.split_whitespace().map(folded).collect();
        let fits = |s: &&Sticky| {
            let low = folded(&s.text);
            let found = words.is_empty() || (open || !s.locked) && words.iter().all(|w| low.contains(w));
            !s.blank() && found && (which == Which::All || s.open() == (which == Which::Open))
        };
        let mut v: Vec<_> = self.all.iter().filter(fits).collect();
        v.sort_by_key(|s| std::cmp::Reverse(s.of()));
        v
    }
    /// The tags on all that is open, the one that is there most often first. What is locked says none.
    pub fn tags(&self) -> Vec<String> {
        let mut v: Vec<(String, usize)> = vec![];
        for t in self.all.iter().filter(|s| s.open() && !s.locked).flat_map(|s| jotted::tags(&s.text)) {
            match v.iter_mut().find(|x| x.0 == t) {
                Some(x) => x.1 += 1,
                None => v.push((t, 1)),
            }
        }
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        v.into_iter().map(|x| x.0).collect()
    }
    fn free(&self) -> u32 {
        self.all.iter().map(|s| s.id).chain(self.thrown.iter().map(|t| t.1.id)).max().unwrap_or(0) + 1
    }
    /// A new one, unless there is an empty one already. It has another colour than the one before it, and looks the same otherwise.
    pub fn add(&mut self, now: i64, day: Option<Date>) -> Option<u32> {
        if let Some(s) = self.all.iter_mut().find(|s| s.open() && s.blank()) {
            (s.made, s.day) = (now, day);
            return Some(s.id);
        }
        if self.opened() >= MOST {
            return None;
        }
        let id = self.free();
        let last = self.all.iter().filter(|s| s.open()).max_by_key(|s| s.id).or(self.all.iter().max_by_key(|s| s.id));
        let colour = last.map_or(0, |s| (s.colour + 1) % TURNS);
        let look = last.map_or(Look::default(), |s| s.look);
        self.all.insert(0, Sticky { id, colour, look, made: now, day, ..Default::default() });
        Some(id)
    }
    fn opened(&self) -> usize {
        self.all.iter().filter(|s| s.open()).count()
    }
    /// Its place is before that one, or after all others.
    pub fn place(&mut self, id: u32, before: Option<u32>) {
        let Some(at) = self.all.iter().position(|s| s.id == id).filter(|_| before != Some(id)) else { return };
        let s = self.all.remove(at);
        let to = before.and_then(|b| self.all.iter().position(|s| s.id == b)).unwrap_or(self.all.len());
        self.all.insert(to, s);
    }
    pub fn pin(&mut self, id: u32, on: bool) -> bool {
        self.change(id, |s| s.pinned = on)
    }
    pub fn tear(&mut self, id: u32, out: bool) -> bool {
        self.change(id, |s| s.out = out && s.open())
    }
    pub fn lock(&mut self, id: u32, on: bool) -> bool {
        self.change(id, |s| s.locked = on)
    }
    pub fn sound(&mut self, id: u32, name: &str) -> bool {
        self.change(id, |s| s.sound = name.into())
    }
    pub fn picture(&mut self, id: u32, name: &str, on: bool) -> bool {
        self.change(id, |s| {
            s.pics.retain(|p| p != name);
            if on && s.pics.len() < PICTURES {
                s.pics.push(name.into());
            }
        })
    }
    /// All pictures somebody may still want to see.
    pub fn pictures(&self) -> Vec<String> {
        self.all.iter().chain(self.thrown.iter().map(|t| &t.1)).flat_map(|s| s.pics.clone()).collect()
    }
    /// How often it comes again, beginning with the day it is on.
    pub fn repeat(&mut self, id: u32, every: Every) -> bool {
        self.change(id, |s| (s.every, s.since) = (every, None))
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
        self.change(id, |s| (s.day, s.since) = (day, None))
    }
    pub fn ring_at(&mut self, id: u32, when: Option<i64>) -> bool {
        self.change(id, |s| {
            if s.alarm.map(Date::of) != when.map(Date::of) {
                s.since = None;
            }
            (s.alarm, s.later) = (when.filter(|_| s.open()), None);
        })
    }
    /// Somebody wants to hear it again at that moment. When it rings the next time after that stays as it is.
    pub fn snooze(&mut self, id: u32, until: i64) -> bool {
        self.change(id, |s| s.later = s.rings().is_some().then_some(until))
    }
    /// It was heard. It rings no more, or on the next day it comes on.
    pub fn heard(&mut self, id: u32, now: i64) -> bool {
        self.change(id, |s| {
            s.later = None;
            let Some(a) = s.alarm.filter(|a| *a <= now) else { return };
            let since = s.since.unwrap_or(Date::of(a));
            let mut next = s.every.next(since, Date::of(a));
            while next.is_some_and(|d| d.at(minutes(a)) <= now) {
                next = next.and_then(|d| s.every.next(since, d));
            }
            s.alarm = next.map(|d| d.at(minutes(a)));
            if s.alarm.is_some() {
                s.since = Some(since);
            }
        })
    }
    /// It is done, and rings no more. Or it was not, after all, and is there again today. One that comes again leaves a completed one
    /// behind and waits for its next day.
    pub fn complete(&mut self, id: u32, on: bool, now: i64) -> bool {
        let left = self.get(id).filter(|s| on && s.open() && s.every != Every::Never).cloned();
        let new = if let Some(mut done) = left {
            done.id = self.free();
            (done.done, done.alarm, done.later, done.every, done.since) = (Some(now), None, None, Every::Never, None);
            (done.pinned, done.out) = (false, false);
            let at = self.all.iter().position(|s| s.id == id).unwrap_or(0);
            self.all.insert(at + 1, done);
            self.change(id, |s| {
                let is = s.current(now);
                let since = s.since.unwrap_or(is);
                let Some(next) = s.every.next(since, is.max(Date::of(now))) else { return };
                (s.day, s.since, s.later) = (Some(next), Some(since), None);
                s.alarm = s.alarm.map(|a| next.at(minutes(a)));
                s.text = jotted::untick(&s.text);
            })
        } else {
            self.change(id, |s| {
                if on && s.open() {
                    (s.done, s.alarm, s.later, s.out) = (Some(now), None, None, false);
                } else if !on {
                    s.done = None;
                }
            })
        };
        while self.all.len() - self.opened() > KEPT {
            let first = self.all.iter().enumerate().filter(|s| !s.1.open()).min_by_key(|s| s.1.done).map(|s| s.0);
            if let Some(i) = first {
                self.all.remove(i);
            }
        }
        new
    }
    /// Those whose time has come, the one that waits longest first.
    pub fn due(&self, now: i64) -> Vec<&Sticky> {
        let mut v: Vec<_> = self.all.iter().filter(|s| s.rings().is_some_and(|a| a <= now)).collect();
        v.sort_by_key(|s| s.rings());
        v
    }
    /// It can be put back as long as nothing else is thrown away. Nobody misses an empty one.
    pub fn throw(&mut self, id: u32) {
        if let Some(at) = self.all.iter().position(|s| s.id == id) {
            let s = self.all.remove(at);
            if !s.blank() {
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
    /// Every window with notes writes them, and so does the bar. What this one has changed since `base`, which is what it knew of the disk,
    /// goes on top of what is there now. Nothing anybody has written gets lost: a note that was thrown away elsewhere while somebody wrote
    /// on it here stays.
    pub fn merge(&mut self, base: &Stickies, disk: Stickies) {
        let ids = |a: &Stickies, b: &Stickies| a.all.iter().map(|s| s.id).filter(|i| b.get(*i).is_some()).collect::<Vec<_>>();
        let moved = ids(self, base) != ids(base, self) || self.all.iter().any(|s| base.get(s.id).is_none());
        if self.told == base.told {
            self.told = disk.told;
        }
        let order: Vec<u32> = disk.all.iter().map(|s| s.id).collect();
        let (mut mine, mut theirs) = (std::mem::take(&mut self.all), vec![]);
        let mut next = mine.iter().chain(&disk.all).map(|s| s.id).max().unwrap_or(0);
        for d in disk.all {
            let at = mine.iter().position(|m| m.id == d.id);
            match (at, base.get(d.id)) {
                (Some(i), Some(b)) => mine[i].merge(b, d),
                (Some(i), None) if mine[i] == d => {}
                (Some(i), None) => {
                    // Both have made a new one at the same moment.
                    next += 1;
                    mine[i].id = next;
                    theirs.push(d);
                }
                (None, Some(b)) if *b == d => {}
                (None, _) => theirs.push(d),
            }
        }
        mine.retain(|m| order.contains(&m.id) || base.get(m.id).is_none_or(|b| b != m));
        theirs.extend(mine);
        self.all = theirs;
        if !moved {
            self.all.sort_by_key(|s| order.iter().position(|o| *o == s.id));
        }
    }
    /// Notes from another computer. Those that are here already are not taken twice. Tells how many came, and how many had no room.
    pub fn take_in(&mut self, new: Vec<Sticky>) -> (usize, usize) {
        let (mut came, mut left) = (0, 0);
        for mut s in new.into_iter().filter(|s| !s.blank()).rev() {
            if self.all.iter().any(|o| o.made == s.made && o.text == s.text) {
                continue;
            }
            if s.open() && self.opened() >= MOST {
                left += 1;
                continue;
            }
            (s.id, s.out) = (self.free(), false);
            s.colour %= COLOURS.len() as u8;
            // A file with a sound is not on this computer, and nobody should be made to look for it on another one.
            if s.sound.contains(['\\', '/', ':']) {
                s.sound.clear();
            }
            self.all.insert(0, s);
            came += 1;
        }
        (came, left)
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
        // This one did not know that there was something on the disk.
        new.merge(&Stickies::default(), old.clone());
        assert_eq!(new.all.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["old", "new"]);
        assert_ne!(new.all[0].id, new.all[1].id);
        let mut twice = Stickies { all: vec![old.all[0].clone(), Sticky { colour: 200, ..old.all[0].clone() }], ..Default::default() };
        twice.repair();
        assert!(twice.all[0].id != twice.all[1].id && (twice.all[1].colour as usize) < COLOURS.len());
        let look = Look { hand: Hand::Pen, size: Size::Huge, bold: true, paper: Paper::Lined };
        let id = new.all[0].id;
        assert!(new.restyle(id, look) && new.plan(id, Some(DAY1)) && new.ring_at(id, Some(77)));
        let kept: Stickies = serde_json::from_str(&serde_json::to_string(&new).unwrap()).unwrap();
        assert_eq!(kept, new);
    }
    #[test]
    fn a_sound_of_another_computer_stays_there() {
        let of = |text: &str, sound: &str| Sticky { text: text.into(), sound: sound.into(), ..Default::default() };
        let mut s = Stickies::default();
        s.take_in(vec![of("a", "Alarm03"), of("b", "-"), of("c", "\\\\server\\x.wav"), of("d", "C:\\x.wav"), of("e", "//server/x.wav")]);
        assert_eq!(s.all.iter().map(|s| s.sound.as_str()).collect::<Vec<_>>(), ["Alarm03", "-", "", "", ""]);
    }
    /// Those of versions before 0.16 have a text and a colour, and nobody knows when they were written.
    #[test]
    fn older_notes_are_read() {
        let s: Stickies = serde_json::from_str(r#"{"all":[{"id":3,"text":"Send mail","colour":1}]}"#).unwrap();
        assert!(s.all[0].now(DAY1) && s.all[0].of().is_none() && s.all[0].look == Look::default());
        assert_eq!(s.history(Which::All, "", true).len(), 1);
    }
    #[test]
    fn a_note_for_a_day_waits_for_it() {
        let (mut s, ids) = with(&["now", "in two days", "tomorrow"]);
        s.plan(ids[1], Some(DAY1.add(2)));
        s.plan(ids[2], Some(DAY1.add(1)));
        let now = |s: &Stickies, d| s.now(d).iter().map(|x| x.id).collect::<Vec<_>>();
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
        let got = |w, f: &str| s.history(w, f, true).iter().map(|x| x.id).collect::<Vec<_>>();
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

    #[test]
    fn what_repeats_finds_its_next_day() {
        let d = |m, d| Date::new(2026, m, d);
        assert_eq!(Every::Day.next(d(5, 1), d(5, 14)), Some(d(5, 15)));
        // The 15th is a Friday.
        assert_eq!(Every::Weekdays.next(d(5, 1), d(5, 14)), Some(d(5, 15)));
        for n in 15..18 {
            assert_eq!(Every::Weekdays.next(d(5, 1), d(5, n)), Some(d(5, 18)));
        }
        assert_eq!(Every::Week.next(d(5, 1), d(5, 1)), Some(d(5, 8)));
        assert_eq!(Every::Week.next(d(5, 1), d(5, 14)), Some(d(5, 15)));
        let mut at = d(1, 31);
        let days: Vec<u8> = (0..4).map(|_| (at = Every::Month.next(d(1, 31), at).unwrap(), at.d).1).collect();
        assert_eq!(days, [28, 31, 30, 31], "it does not forget the 31st");
        assert_eq!(Every::Month.next(d(5, 20), d(9, 19)), Some(d(9, 20)));
        assert_eq!(Every::Year.next(Date::new(2024, 2, 29), d(5, 1)), Some(Date::new(2027, 2, 28)));
        assert_eq!(Every::Never.next(d(5, 1), d(5, 1)), None);
        assert_eq!(Every::Week.next(d(6, 1), d(5, 1)), Some(d(6, 1)), "it has not begun");
    }
    #[test]
    fn a_note_that_repeats_comes_again_when_it_is_completed() {
        let (mut s, id) = with(&["Water\n☑ fern"]);
        let id = id[0];
        let day = Date::new(2026, 5, 14);
        s.ring_at(id, Some(day.at(540)));
        s.repeat(id, Every::Week);
        s.tear(id, true);
        // A day late.
        assert!(s.complete(id, true, day.add(1).at(600)));
        let n = s.get(id).unwrap().clone();
        assert_eq!((n.day, n.alarm, n.text.as_str(), n.open(), n.out), (Some(day.add(7)), Some(day.add(7).at(540)), "Water\n☐ fern", true, true));
        assert!(s.now(day.add(1)).is_empty() && s.now(day.add(7)).len() == 1);
        let done = s.history(Which::Done, "", true);
        assert_eq!((done.len(), done[0].text.as_str(), done[0].every, done[0].alarm), (1, "Water\n☑ fern", Every::Never, None));
        // Before its time.
        s.complete(id, true, day.add(3).at(600));
        assert_eq!(s.get(id).unwrap().day, Some(day.add(14)));
        for (n, on) in [(14, true), (21, true), (22, false), (7, false)] {
            assert_eq!(s.on(day.add(n)).len(), on as usize, "{n}");
        }
    }
    #[test]
    fn what_was_heard_rings_on_its_next_day() {
        let (mut s, id) = with(&["Pills"]);
        let id = id[0];
        let day = Date::new(2026, 5, 14);
        s.ring_at(id, Some(day.at(540)));
        s.repeat(id, Every::Day);
        // Asked to ring later, it still rings at nine tomorrow.
        s.snooze(id, day.at(700));
        assert!(s.due(day.at(699)).is_empty() && s.due(day.at(700)).len() == 1);
        s.heard(id, day.at(700));
        assert_eq!(s.get(id).unwrap().rings(), Some(day.add(1).at(540)));
        // The computer was off for days: the one of today is still to come.
        s.heard(id, day.add(5).at(500));
        assert_eq!(s.get(id).unwrap().rings(), Some(day.add(5).at(540)));
        s.repeat(id, Every::Never);
        s.heard(id, day.add(5).at(541));
        assert_eq!(s.get(id).unwrap().rings(), None);
        assert!(!s.snooze(id, 1), "nothing rings");
    }
    #[test]
    fn pinned_ones_come_first_and_the_rest_stays_where_it_was_put() {
        let (mut s, id) = with(&["a", "b", "c", "d"]);
        let read = |s: &Stickies| s.now(DAY1).iter().map(|s| s.text.clone()).collect::<String>();
        assert_eq!(read(&s), "dcba");
        s.place(id[0], Some(id[2]));
        assert_eq!(read(&s), "dacb");
        s.place(id[3], None);
        assert_eq!(read(&s), "acbd");
        s.place(id[1], Some(id[1]));
        s.pin(id[1], true);
        assert_eq!(read(&s), "bacd");
    }
    #[test]
    fn two_windows_write_on_different_notes() {
        let (base, id) = with(&["a", "b", "c"]);
        let (mut one, mut two) = (base.clone(), base.clone());
        one.write(id[0], "a1");
        one.throw(id[2]);
        let new = one.add(DAY1.at(700), None).unwrap();
        one.write(new, "new");
        two.write(id[1], "b2");
        two.recolour(id[0], 5);
        two.pin(id[2], false);
        // One is on the disk by the time two writes.
        two.merge(&base, one.clone());
        let a = two.get(id[0]).unwrap();
        assert_eq!((a.text.as_str(), a.colour), ("a1", 5), "both have changed the same note");
        assert_eq!(two.all.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["new", "b2", "a1"]);
        // And one reads what two has written.
        let mut again = one.clone();
        again.merge(&one, two.clone());
        assert_eq!(again.all, two.all);
        // Somebody writes on what is thrown away elsewhere.
        let mut writes = base.clone();
        writes.write(id[2], "c, and more");
        writes.merge(&base, one.clone());
        assert_eq!(writes.get(id[2]).unwrap().text, "c, and more");
        // The other way round: thrown away here, written on there.
        let mut gone = base.clone();
        gone.throw(id[1]);
        gone.merge(&base, two.clone());
        assert_eq!(gone.get(id[1]).unwrap().text, "b2");
        // Another order.
        let mut turned = base.clone();
        turned.place(id[0], Some(id[2]));
        turned.merge(&base, base.clone());
        assert_eq!(turned.all.iter().map(|s| s.id).collect::<Vec<_>>(), [id[0], id[2], id[1]]);
        // Both begin one at the same moment.
        let (mut x, mut y) = (base.clone(), base.clone());
        let (i, j) = (x.add(5, None).unwrap(), y.add(6, None).unwrap());
        x.write(i, "x");
        y.write(j, "y");
        y.merge(&base, x);
        assert_eq!(y.all.len(), 5);
        let ids: std::collections::HashSet<u32> = y.all.iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), 5);
    }
    #[test]
    fn notes_from_another_computer_come_once() {
        let (mut s, _) = with(&["a", "b"]);
        let (other, _) = with(&["b", "c", ""]);
        assert_eq!(s.take_in(other.all.clone()), (1, 0));
        assert_eq!(s.take_in(other.all), (0, 0));
        assert_eq!(s.all.len(), 3);
        let many = (0..200).map(|n| Sticky { text: n.to_string(), made: n, ..Default::default() }).collect();
        assert_eq!(s.take_in(many), (MOST - 3, 200 + 3 - MOST));
    }
    #[test]
    fn what_is_locked_is_not_found() {
        let (mut s, id) = with(&["secret #work", "open #home"]);
        s.lock(id[0], true);
        assert_eq!(s.history(Which::All, "secret", false).len(), 0);
        assert_eq!(s.history(Which::All, "secret", true).len(), 1);
        assert_eq!(s.history(Which::All, "", false).len(), 2, "but it is there");
        assert_eq!(s.tags(), ["home"]);
    }
}
