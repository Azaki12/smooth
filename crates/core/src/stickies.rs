//! Sticky notes: a text each, how it looks, the day it is for, when it rings, how often it comes again, and when it was completed.
//! What is in the text itself, such as boxes to tick, tags and links, is in `jotted`.
use crate::date::{minutes, Date, DAY};
use crate::edit;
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
    /// It rings so many days after the one it is for, or before that. Nothing: as the two are now.
    pub gap: Option<i64>,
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
    /// Nothing was done with it yet, so it can be the next new one.
    fn fresh(&self) -> bool {
        self.open() && self.blank() && !self.locked && !self.pinned && !self.out && self.rings().is_none() && self.every == Every::Never
    }
    /// The day it is on now, out of those it comes on.
    fn current(&self) -> Option<Date> {
        self.day.or(self.alarm.map(Date::of))
    }
    /// Whether that is the day it is on now, or one it comes on after that.
    fn comes_on(&self, day: Date) -> bool {
        self.current().is_some_and(|n| n == day || n < day && self.every.next(self.since.unwrap_or(n), day.add(-1)) == Some(day))
    }
    /// How many days after the one it is for it rings.
    fn gap(&self) -> i64 {
        let (Some(day), Some(rings)) = (self.day, self.alarm.map(Date::of)) else { return 0 };
        // The alarm may already be the one of a later day. Then it belongs to the day it is closest to.
        let later = self.every.next(self.since.unwrap_or(day), rings.add(-1)).filter(|d| *d > day);
        let near = [Some(day), later].into_iter().flatten().map(|d| rings.days() - d.days()).min_by_key(|n| n.abs());
        self.gap.or(near).unwrap_or(0)
    }
    /// When it rings the next time after `now`, from the one it comes on that day on.
    fn rings_after(&self, day: Date, now: i64) -> Option<i64> {
        let (at, gap) = (minutes(self.alarm?), self.gap());
        let since = self.since.or(self.current())?;
        let near = Date::of(now).add(-gap - 1);
        let mut on = if day < near { self.every.next(since, near.add(-1))? } else { day };
        while on.add(gap).at(at) <= now {
            on = self.every.next(since, on)?;
        }
        Some(on.add(gap).at(at))
    }
    /// The time it rings at on that day, also on those it comes on later.
    pub fn time_on(&self, day: Date) -> Option<i64> {
        let next = self.rings().filter(|a| Date::of(*a) == day);
        let again = || self.alarm.filter(|_| self.open() && self.every != Every::Never && self.comes_on(day.add(-self.gap()))).map(|a| day.at(minutes(a)));
        next.or_else(again)
    }
    /// Whether it has something to do with that day.
    pub fn falls_on(&self, day: Date) -> bool {
        self.open() && (self.comes_on(day) || self.time_on(day).is_some())
    }
    /// What no calendar has is no day, and a colour is one of ours. Somebody may have written it by hand, or the file is damaged.
    fn mend(&mut self) {
        let day = |d: &Date| (1970..=2200).contains(&d.y) && (1..=12).contains(&d.m) && (1..=d.month_len()).contains(&d.d);
        let moment = |at: &i64| (0..Date::new(2201, 1, 1).at(0)).contains(at);
        self.colour %= COLOURS.len() as u8;
        (self.day, self.since) = (self.day.filter(day), self.since.filter(day));
        (self.alarm, self.later) = (self.alarm.filter(moment), self.later.filter(moment));
        self.done = self.done.map(|at| if moment(&at) { at } else { 0 });
        self.made = Some(self.made).filter(moment).unwrap_or(0);
        self.gap = self.gap.filter(|n| (-3660..=3660).contains(n));
    }
    /// The first line of it with something on it, as it is read out.
    pub fn title(&self) -> &str {
        self.text.lines().map(jotted::plain).find(|l| !l.is_empty()).unwrap_or("")
    }
    /// What this program has changed since `base`, and for the rest what is on the disk.
    fn merge(&mut self, base: &Sticky, disk: Sticky) {
        // A field that is forgotten here does not compile.
        let Sticky { id: _, text, colour, look, made, day, alarm, later, done, every, since, gap, sound, pinned, out, locked, pics } = disk;
        macro_rules! each {
            ($($f:ident),+) => { $(if self.$f == base.$f { self.$f = $f; })+ };
        }
        each!(text, colour, look, made, day, alarm, later, done, every, since, gap, sound, pinned, out, locked, pics);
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
        v.sort_by_key(|s| s.time_on(day).unwrap_or(i64::MAX));
        v
    }
    /// What was for an earlier day and is not done, the last day first. What is there on that day anyway is not among them.
    pub fn overdue(&self, day: Date) -> Vec<&Sticky> {
        let mut v: Vec<_> = self.all.iter().filter(|s| s.open() && !s.blank() && s.day.is_some_and(|d| d < day) && !s.falls_on(day)).collect();
        v.sort_by_key(|s| std::cmp::Reverse(s.day));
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
    /// A new one, unless there is an empty one already that nothing was done with. It has another colour than the one before it, and looks the same otherwise.
    pub fn add(&mut self, now: i64, day: Option<Date>) -> Option<u32> {
        if let Some(s) = self.all.iter_mut().find(|s| s.fresh()) {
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
        self.change(id, |s| (s.every, s.since, s.gap) = (every, None, None))
    }
    /// Whatever wrote it: it is kept as a field has it, which counts its letters. What is too long ends earlier.
    pub fn write(&mut self, id: u32, text: &str) -> bool {
        self.change(id, |s| s.text = kept(text))
    }
    pub fn recolour(&mut self, id: u32, colour: u8) -> bool {
        self.change(id, |s| s.colour = colour % COLOURS.len() as u8)
    }
    pub fn restyle(&mut self, id: u32, look: Look) -> bool {
        self.change(id, |s| s.look = look)
    }
    pub fn plan(&mut self, id: u32, day: Option<Date>) -> bool {
        self.change(id, |s| (s.day, s.since, s.gap) = (day, None, None))
    }
    pub fn ring_at(&mut self, id: u32, when: Option<i64>) -> bool {
        self.change(id, |s| {
            if s.alarm.map(Date::of) != when.map(Date::of) {
                s.gap = None;
                // Without a day of its own it comes on those it rings on.
                if s.day.is_none() {
                    s.since = None;
                }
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
            let (Some(_), Some(day)) = (s.alarm.filter(|a| *a <= now), s.current()) else { return };
            let (next, gap) = (s.rings_after(day, now), s.gap());
            if next.is_some() {
                (s.since, s.gap) = (s.since.or(Some(day)), Some(gap));
            }
            s.alarm = next;
        })
    }
    /// Nobody has answered, and by now it is the next day it rings on, or a later one: that is the one that waits from now on. Tells whether
    /// there was such a note.
    pub fn ring_again(&mut self, now: i64) -> bool {
        let mut any = false;
        for s in self.all.iter_mut().filter(|s| s.open()) {
            let (Some(a), Some(day)) = (s.alarm.filter(|a| *a <= now), s.current()) else { continue };
            let (gap, since) = (s.gap(), s.since.unwrap_or(day));
            let next = |a: i64| s.every.next(since, Date::of(a).add(-gap)).map(|d| d.add(gap).at(minutes(a))).filter(|a| *a <= now);
            let Some(last) = std::iter::successors(next(a), |a| next(*a)).last() else { continue };
            (s.alarm, s.since, s.gap) = (Some(last), Some(since), Some(gap));
            s.later = s.later.filter(|l| *l > last);
            any = true;
        }
        any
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
                let (today, gap) = (Date::of(now), s.gap());
                let is = s.current().unwrap_or(today);
                let since = s.since.unwrap_or(is);
                // Without a day of its own it comes on those it rings on, and an alarm of a later day is one that is still to come:
                // somebody has already heard the one of today, or it only begins then.
                let to_come = s.day.is_none() && s.alarm.is_some_and(|a| Date::of(a) > today);
                let rings = |d: Date| s.alarm.is_some_and(|a| d.add(gap).at(minutes(a)) > now);
                let mut next = if to_come { Some(is) } else { s.every.next(since, is.max(today.add(-1))) };
                // The one of today is over, unless what was completed is an older one and today it still rings.
                if next == Some(today) && !rings(today) {
                    next = s.every.next(since, today);
                }
                let Some(next) = next else { return };
                s.alarm = s.rings_after(next, now);
                (s.day, s.since, s.gap, s.later) = (Some(next), Some(since), Some(gap), None);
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
    /// Notes from another computer. Those that are here already are not taken twice.
    pub fn take_in(&mut self, new: Vec<Sticky>) -> Came {
        let mut n = Came::default();
        let here: Vec<i64> = self.all.iter().filter(|s| s.open() && s.made > 0).map(|s| s.made).collect();
        for mut s in new.into_iter().filter(|s| !s.blank()).rev() {
            s.mend();
            s.text = kept(&s.text);
            if self.all.iter().any(|o| o.made == s.made && o.text == s.text) {
                continue;
            }
            if s.open() && self.opened() >= MOST {
                n.left += 1;
                continue;
            }
            n.twice += (s.open() && here.contains(&s.made)) as usize;
            (s.id, s.out) = (self.free(), false);
            // A file with a sound is not on this computer, and nobody should be made to look for it on another one.
            if s.sound.contains(['\\', '/', ':']) {
                s.sound.clear();
            }
            self.all.insert(0, s);
            n.new += 1;
        }
        n
    }
    /// Two programs may have written them, or somebody by hand.
    pub fn repair(&mut self) {
        let mut seen = std::collections::HashSet::new();
        for s in &mut self.all {
            s.mend();
            while !seen.insert(s.id) {
                s.id = s.id.wrapping_add(1);
            }
        }
    }
}

/// A text as a note has it.
pub fn kept(text: &str) -> String {
    edit::lines(text).chars().take(edit::LONGEST).collect()
}
/// What became of notes from another computer: how many are new, how many had no room, and how many are here in two versions now,
/// because one of them was changed since they parted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Came {
    pub new: usize,
    pub left: usize,
    pub twice: usize,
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
    const MON: Date = Date { y: 2027, m: 1, d: 4 };
    fn at(day: i64, h: i64, m: i64) -> i64 {
        MON.add(day).at(h * 60 + m)
    }
    fn again(day: Option<i64>, rings: i64, every: Every) -> (Stickies, u32) {
        let (mut s, id) = with(&["x"]);
        s.plan(id[0], day.map(|d| MON.add(d)));
        s.ring_at(id[0], Some(rings));
        s.repeat(id[0], every);
        (s, id[0])
    }
    #[test]
    fn completing_never_skips_a_day() {
        let next = |s: &Stickies, id| s.get(id).unwrap().rings();
        for own in [None, Some(1)] {
            // In the pill, after it was dismissed, and after it was put off.
            for how in 0..3 {
                let (mut s, id) = again(own, at(1, 9, 0), Every::Day);
                match how {
                    1 => _ = s.heard(id, at(1, 9, 1)),
                    2 => _ = s.snooze(id, at(1, 9, 10)),
                    _ => {}
                }
                s.complete(id, true, at(1, 9, 11));
                assert_eq!((next(&s, id), s.get(id).unwrap().day), (Some(at(2, 9, 0)), Some(MON.add(2))), "{own:?} {how}");
            }
        }
        // The evening before: that is not the one of tomorrow.
        let (mut s, id) = again(None, at(1, 9, 0), Every::Day);
        s.complete(id, true, at(0, 21, 0));
        assert_eq!(next(&s, id), Some(at(1, 9, 0)));
        // Today, but before it rings: today is done.
        let (mut s, id) = again(None, at(1, 9, 0), Every::Day);
        s.complete(id, true, at(1, 8, 0));
        assert_eq!(next(&s, id), Some(at(2, 9, 0)));
        // The one of Friday on Monday, before the one of Monday.
        for own in [None, Some(-3)] {
            let (mut s, id) = again(own, at(-3, 9, 0), Every::Weekdays);
            s.complete(id, true, at(0, 8, 0));
            assert_eq!((next(&s, id), s.now(MON).len()), (Some(at(0, 9, 0)), 1), "{own:?}");
            let (mut s, id) = again(own, at(-3, 9, 0), Every::Weekdays);
            s.complete(id, true, at(0, 10, 0));
            assert_eq!((next(&s, id), s.now(MON).len()), (Some(at(1, 9, 0)), 0), "{own:?}");
        }
    }
    #[test]
    fn an_alarm_keeps_its_distance_from_the_day() {
        // For Friday, and it says so on Thursday evening. Then for Monday, and it asks on Wednesday.
        for (day, rings, h) in [(4, 3, 18), (0, 2, 15)] {
            for how in 0..3 {
                let (mut s, id) = again(Some(day), at(rings, h, 0), Every::Week);
                if how > 0 {
                    s.heard(id, at(rings, h, 1));
                    assert_eq!(s.get(id).unwrap().rings(), Some(at(rings + 7, h, 0)));
                }
                if how > 1 {
                    // Another time on the same day.
                    s.ring_at(id, Some(at(rings + 7, h, 0) + 60));
                    s.ring_at(id, Some(at(rings + 7, h, 0)));
                }
                for week in 1..4 {
                    s.complete(id, true, at(rings + 7 * week - 7, h, 5));
                    let n = s.get(id).unwrap();
                    assert_eq!((n.day, n.rings()), (Some(MON.add(day + 7 * week)), Some(at(rings + 7 * week, h, 0))), "{day} {how} {week}");
                }
            }
        }
        // The calendar has the day and the evening before, each with what is true for it.
        let (s, id) = again(Some(4), at(3, 18, 0), Every::Week);
        let times: Vec<_> = (0..14).filter(|d| s.on(MON.add(*d)).len() == 1).map(|d| (d, s.get(id).unwrap().time_on(MON.add(d)))).collect();
        assert_eq!(times, [(3, Some(at(3, 18, 0))), (4, None), (10, Some(at(10, 18, 0))), (11, None)]);
        // It was put off: that is when it rings, and later it is as always.
        let (mut s, id) = again(None, at(1, 9, 0), Every::Day);
        s.snooze(id, at(1, 20, 0));
        assert_eq!([1, 2].map(|d| s.get(id).unwrap().time_on(MON.add(d))), [Some(at(1, 20, 0)), Some(at(2, 9, 0))]);
        // The last day of each month, a day before.
        let (mut s, id) = with(&["rent"]);
        let d = |m, d| Date::new(2027, m, d);
        s.plan(id[0], Some(d(1, 31)));
        s.ring_at(id[0], Some(d(1, 30).at(600)));
        s.repeat(id[0], Every::Month);
        let days: Vec<_> = (0..4)
            .map(|_| {
                let a = s.get(id[0]).unwrap().rings().unwrap();
                s.complete(id[0], true, a + 60);
                Date::of(a)
            })
            .collect();
        assert_eq!(days, [d(1, 30), d(2, 27), d(3, 30), d(4, 29)]);
    }
    #[test]
    fn an_alarm_nobody_answers_rings_again_the_next_time() {
        for own in [None, Some(1)] {
            let (mut s, id) = again(own, at(1, 9, 0), Every::Day);
            assert!(!s.ring_again(at(1, 9, 5)) && !s.ring_again(at(2, 8, 59)));
            assert!(s.ring_again(at(2, 9, 0)) && !s.ring_again(at(2, 9, 1)));
            assert_eq!(s.due(at(2, 9, 0))[0].rings(), Some(at(2, 9, 0)));
            // The computer was off for a week.
            assert!(s.ring_again(at(9, 12, 0)));
            assert_eq!(s.get(id).unwrap().rings(), Some(at(9, 9, 0)));
            s.heard(id, at(9, 12, 0));
            assert_eq!(s.get(id).unwrap().rings(), Some(at(10, 9, 0)));
        }
        // Put off until a time that is over by then, and until one that is not.
        for (until, rings) in [(at(1, 9, 30), at(2, 9, 0)), (at(2, 11, 0), at(2, 11, 0))] {
            let (mut s, id) = again(None, at(1, 9, 0), Every::Day);
            s.snooze(id, until);
            assert!(s.ring_again(at(2, 9, 0)));
            assert_eq!(s.get(id).unwrap().rings(), Some(rings));
        }
        let (mut s, _) = again(None, at(1, 9, 0), Every::Never);
        assert!(!s.ring_again(at(30, 9, 0)));
    }
    #[test]
    fn what_was_not_done_is_overdue() {
        let (mut s, ids) = with(&["bank", "tax", "today", "always", ""]);
        for (id, d) in ids.iter().zip([Some(0), Some(-9), Some(1), None, Some(0)]) {
            s.plan(*id, d.map(|d| MON.add(d)));
        }
        assert_eq!(s.overdue(MON.add(1)).iter().map(|x| x.text.as_str()).collect::<Vec<_>>(), ["bank", "tax"]);
        s.repeat(ids[0], Every::Day);
        assert_eq!(s.overdue(MON.add(1)).len(), 1, "that one is there today anyway");
    }
    #[test]
    fn only_a_note_nothing_was_done_with_is_the_next_new_one() {
        let does: [fn(&mut Stickies, u32); 5] =
            [|s, i| _ = s.lock(i, true), |s, i| _ = s.pin(i, true), |s, i| _ = s.tear(i, true), |s, i| _ = s.repeat(i, Every::Day), |s, i| _ = s.ring_at(i, Some(9))];
        for (n, f) in does.iter().enumerate() {
            let mut s = Stickies::default();
            let a = s.add(1, None).unwrap();
            f(&mut s, a);
            let b = s.add(2, None).unwrap();
            assert_ne!(a, b, "{n}");
            assert_eq!(s.add(3, None), Some(b), "{n}");
        }
    }
    #[test]
    fn a_text_from_elsewhere_is_like_a_written_one() {
        let (mut s, id) = with(&["x"]);
        s.write(id[0], "Shop\r\n☐ milk\r\n☐ tea\u{0}\u{7}\rend");
        assert_eq!(s.get(id[0]).unwrap().text, "Shop\n☐ milk\n☐ tea\nend");
        s.write(id[0], &"é".repeat(50_000));
        assert_eq!(s.get(id[0]).unwrap().text.chars().count(), edit::LONGEST);
        s.take_in(vec![Sticky { text: "a\r\nb".into(), ..Default::default() }]);
        assert_eq!(s.all[0].text, "a\nb");
    }
    /// Whatever is in a file, everything can be done with it, and soon.
    #[test]
    fn a_damaged_note_does_no_harm() {
        let day = |y, m, d| Some(Date { y, m, d });
        let days = [None, day(2027, 13, 99), day(2027, 0, 0), day(2027, 2, 30), day(i32::MAX, 12, 31), day(i32::MIN, 1, 1), day(1970, 1, 1), day(2200, 12, 31)];
        let times = [None, Some(i64::MIN), Some(i64::MAX), Some(-100_000_000_000_000), Some(0), Some(Date::new(2200, 12, 31).at(0))];
        let begun = std::time::Instant::now();
        for every in Every::ALL {
            for d in days {
                for since in days {
                    for t in times {
                        let one = Sticky { text: "x".into(), day: d, since, alarm: t, later: times[1], done: None, made: i64::MAX, gap: Some(i64::MIN), every: *every, ..Default::default() };
                        let mut s = Stickies::default();
                        s.take_in(vec![one]);
                        let (id, now) = (s.all[0].id, at(0, 10, 0));
                        let _ = (s.now(MON).len(), s.on(MON).len(), s.overdue(MON).len(), s.due(now).len(), s.history(Which::All, "", true).len());
                        s.ring_again(now);
                        s.heard(id, now);
                        s.complete(id, true, now);
                        s.complete(id, false, now);
                    }
                }
            }
        }
        assert!(begun.elapsed().as_secs() < 20, "{:?}", begun.elapsed());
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
        // These were all written in the same second.
        assert_eq!(s.take_in(other.all.clone()).new, 1);
        assert_eq!(s.take_in(other.all), Came::default());
        assert_eq!(s.all.len(), 3);
        let many = (0..200).map(|n| Sticky { text: n.to_string(), made: n, ..Default::default() }).collect();
        assert_eq!(s.take_in(many), Came { new: MOST - 3, left: 200 + 3 - MOST, twice: 0 });
        // One that was changed there since the last time.
        let mut home = Stickies::default();
        let id = home.add(77, None).unwrap();
        home.write(id, "☐ milk");
        let mut away = home.clone();
        away.write(id, "☑ milk");
        assert_eq!((home.take_in(away.all), home.all.len()), (Came { new: 1, left: 0, twice: 1 }, 2));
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
