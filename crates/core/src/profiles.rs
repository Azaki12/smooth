//! Several bars to change between: one for work, one for games. The one that is in use is the `bar` of the settings; what a profile
//! holds is how it was left the last time.
use crate::config::Bar;
use crate::date::Date;
use serde::{Deserialize, Serialize};

/// In minutes.
const DAY: u16 = 24 * 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum When {
    #[default]
    Never,
    Time,
    App,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Days {
    Every,
    #[default]
    Work,
    Weekend,
}
impl Days {
    /// 0 is Monday.
    fn has(self, weekday: usize) -> bool {
        match self {
            Days::Every => true,
            Days::Work => weekday < 5,
            Days::Weekend => weekday >= 5,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub id: u32,
    pub name: String,
    /// When it takes over by itself.
    pub when: When,
    pub days: Days,
    /// Minutes of the day. One that ends before it begins goes on after midnight.
    pub from: u16,
    pub to: u16,
    /// While this app is open.
    pub app: String,
    pub bar: Bar,
}
impl Default for Profile {
    fn default() -> Profile {
        Profile { id: 0, name: String::new(), when: When::Never, days: Days::Work, from: 9 * 60, to: 17 * 60, app: String::new(), bar: Bar::default() }
    }
}
impl Profile {
    /// If it is time for it: the day on which that time began, as `Date::days` counts them.
    fn due(&self, day: i64, minute: u16) -> Option<i64> {
        let on = |d| self.days.has(Date::from_days(d).weekday());
        if self.from < self.to {
            return (on(day) && (self.from..self.to).contains(&minute)).then_some(day);
        }
        if on(day) && minute >= self.from {
            return Some(day);
        }
        (on(day - 1) && minute < self.to).then_some(day - 1)
    }
    /// For how long it is there, in minutes. From midnight to midnight is a whole day.
    fn long(&self) -> u16 {
        match (self.to + DAY - self.from) % DAY {
            0 => DAY,
            n => n,
        }
    }
}

/// What there was before a profile came by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Before {
    pub asked: Option<u32>,
    pub day: i64,
    pub now: u32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profiles {
    /// The one whose bar this is.
    pub now: Option<u32>,
    /// What was wanted the last time anybody looked. Only when that changes something happens, so a choice of the user stays.
    pub asked: Option<u32>,
    /// The day on which the time of that one began, 0 for one that came with an app. On another day it comes anew.
    pub day: i64,
    /// The way back when what brought this one is over: a game can come while it is time for work. Empty after a choice of the user.
    pub back: Vec<Before>,
    pub list: Vec<Profile>,
}
impl Profiles {
    pub fn get(&self, id: u32) -> Option<&Profile> {
        self.list.iter().find(|p| p.id == id)
    }
    pub fn get_mut(&mut self, id: u32) -> Option<&mut Profile> {
        self.list.iter_mut().find(|p| p.id == id)
    }
    /// Which one should be in use, and since which day: an open app counts more than the time, a short time more than a long one
    /// around it, and of two that are equally long the one that has begun last.
    pub fn wanted(&self, open: impl Fn(&str) -> bool, day: i64, minute: u16) -> Option<(u32, i64)> {
        if let Some(p) = self.list.iter().find(|p| p.when == When::App && !p.app.is_empty() && open(&p.app)) {
            return Some((p.id, 0));
        }
        let due = self.list.iter().filter(|p| p.when == When::Time).filter_map(|p| Some((p, p.due(day, minute)?)));
        due.min_by_key(|(p, d)| (p.long(), -d * DAY as i64 - p.from as i64)).map(|(p, d)| (p.id, d))
    }
    fn take(&mut self, id: u32, bar: &mut Bar) {
        let Some(mut to) = self.get(id).map(|p| p.bar.clone()).filter(|_| self.now != Some(id)) else { return };
        // The buttons are the same everywhere. Whether they are on the bar is up to each of them.
        to.buttons.clone_from(&bar.buttons);
        let was = std::mem::replace(bar, to);
        if let Some(p) = self.now.and_then(|n| self.get_mut(n)) {
            p.bar = was;
        }
        self.now = Some(id);
    }
    /// The user wants this one, until they or something new wants another.
    pub fn choose(&mut self, id: u32, bar: &mut Bar) {
        self.take(id, bar);
        self.back.clear();
    }
    /// What `wanted` says now.
    pub fn follow(&mut self, wanted: Option<u32>, day: i64, bar: &mut Bar) {
        if (wanted, day) == (self.asked, self.day) {
            return;
        }
        if wanted.is_some() && wanted == self.asked {
            // Its time was over while nobody looked, and has come again.
            self.follow(None, 0, bar);
        }
        let was = Before { asked: std::mem::replace(&mut self.asked, wanted), day: std::mem::replace(&mut self.day, day), now: self.now.unwrap_or(0) };
        let Some(id) = wanted else {
            // Whatever else has been over since then, too.
            let to = self.back.iter().find(|b| b.asked.is_none()).or(self.back.first()).map(|b| b.now);
            self.back.clear();
            return to.into_iter().for_each(|to| self.take(to, bar));
        };
        if let Some(i) = self.back.iter().position(|b| b.asked == wanted) {
            let b = self.back[i];
            self.back.truncate(i);
            if b.day == day {
                return self.take(b.now, bar);
            }
            if self.back.is_empty() {
                self.back.push(Before { asked: None, day: 0, now: b.now });
            }
        } else if self.now.is_some() {
            self.back.push(was);
        }
        self.take(id, bar);
    }
    /// A new one that starts as the bar is, and is in use from now on. The first one also keeps the bar as it is under a name.
    pub fn add(&mut self, bar: &Bar, first: &str, name: &str) -> u32 {
        let new = |id, name: &str| Profile { id, name: name.into(), bar: bar.clone(), ..Default::default() };
        if self.list.is_empty() {
            self.list.push(new(1, first));
            self.now = Some(1);
        }
        let id = self.list.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        self.list.push(new(id, name));
        self.choose(id, &mut bar.clone());
        id
    }
    /// The bar goes back to another one if this was in use.
    pub fn remove(&mut self, id: u32, bar: &mut Bar) {
        if self.now == Some(id) {
            let other = self.back.first().map(|b| b.now).filter(|b| *b != id).or_else(|| self.list.iter().map(|p| p.id).find(|p| *p != id));
            if let Some(o) = other {
                self.choose(o, bar);
            }
        }
        self.list.retain(|p| p.id != id);
        self.repair();
    }
    pub fn repair(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.list.retain(|p| seen.insert(p.id));
        for p in &mut self.list {
            p.bar.repair();
            (p.from, p.to) = (p.from.min(24 * 60 - 1), p.to.min(24 * 60 - 1));
        }
        self.now = self.now.filter(|id| seen.contains(id));
        self.asked = self.asked.filter(|id| seen.contains(id));
        self.day = if self.asked.is_some() { self.day } else { 0 };
        self.back.retain(|b| seen.contains(&b.now) && b.asked.is_none_or(|a| seen.contains(&a)));
        // The bar always belongs to one of them.
        self.now = self.now.or(self.list.first().map(|p| p.id));
    }
}

/// Digits of other scripts as 0–9, and full-width signs as the usual ones.
fn plain(c: char) -> char {
    let zero = [0x660, 0x6f0, 0x966, 0xff10].into_iter().find(|z| (*z..z + 10).contains(&(c as u32)));
    match (zero, c) {
        (Some(z), _) => (b'0' + (c as u32 - z) as u8) as char,
        (_, '：') => ':',
        _ => c,
    }
}
/// The digits a text begins with, which are taken off it, and how many they are.
fn number(rest: &mut &str) -> Option<(u16, usize)> {
    let (n, after) = rest.split_at(rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len()));
    *rest = after;
    Some((n.parse().ok()?, n.len()))
}
/// `Some(true)`: it says in this text that it is after noon.
fn half(text: &str, before: &[&str], after: &[&str]) -> Option<bool> {
    let starts = |all: &[&str]| all.iter().any(|a| text.starts_with(a));
    if starts(after) {
        return Some(true);
    }
    starts(before).then_some(false)
}
/// `9:00 – 17:00`, `9-5`, `9 am to 5:30 pm`, `0-24`: from when until when, in minutes.
pub fn hours(text: &str) -> Option<(u16, u16)> {
    let text: String = text.to_lowercase().chars().map(plain).collect();
    // Minutes, whether it says which half of the day, and whether it is written as only a clock with 24 hours has it.
    let mut out: Vec<(u16, bool, bool)> = vec![];
    let mut rest = text.as_str();
    while let Some(at) = rest.find(|c: char| c.is_ascii_digit()) {
        let ahead = rest[..at].trim_end();
        let first = [("上午", false), ("午前", false), ("오전", false), ("下午", true), ("午後", true), ("오후", true)].into_iter().find(|w| ahead.ends_with(w.0)).map(|w| w.1);
        rest = &rest[at..];
        let (mut hour, digits) = number(&mut rest)?;
        let mut minute = 0;
        if digits > 2 {
            // `0900`
            (hour, minute) = (hour / 100, hour % 100);
        } else if let Some(mut r) = rest.strip_prefix([':', '.', 'h']).filter(|r| r.starts_with(|c: char| c.is_ascii_digit())) {
            minute = number(&mut r)?.0;
            rest = r;
        }
        let tight: String = rest.chars().filter(|c| !matches!(c, '.' | ' ' | '\u{a0}' | '\u{202f}')).take(2).collect();
        let half = first.or_else(|| half(&tight, &["am", "ص"], &["pm", "م"]));
        if let Some(late) = half {
            if hour == 0 || hour > 12 {
                return None;
            }
            hour = hour % 12 + if late { 12 } else { 0 };
        }
        if hour > 24 || minute > 59 || hour == 24 && minute > 0 {
            return None;
        }
        out.push((hour * 60 + minute, half.is_some(), digits > 2 || digits == 2 && hour < 10));
    }
    let [(a, _, _), (mut b, said, whole)] = out[..] else { return None };
    // `9-5` is a day at work, and not from morning until the next one.
    if !said && !whole && (5 * 60..12 * 60).contains(&a) && (60..=a).contains(&b) {
        b += 12 * 60;
    }
    let (a, b) = (a % DAY, b % DAY);
    (a != b || a == 0).then_some((a, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Edge};

    /// The number of a day that is one.
    const MONDAY: i64 = 4;
    fn bar(edge: Edge) -> Bar {
        Bar { edge, ..Default::default() }
    }
    #[test]
    fn the_buttons_are_the_same_everywhere() {
        let (mut p, mut b) = three();
        b.add_button();
        b.buttons[0].target = "https://new.example".into();
        for id in [2, 3, 1] {
            p.choose(id, &mut b);
            assert_eq!((b.buttons.len(), b.buttons[0].target.as_str()), (1, "https://new.example"), "{id}");
        }
        b.remove_button(1);
        p.choose(2, &mut b);
        assert!(b.buttons.is_empty());
    }
    /// Everyday at the bottom, Work at the top, Games at the left; Everyday is in use.
    fn three() -> (Profiles, Bar) {
        let (mut p, mut b) = (Profiles::default(), bar(Edge::Bottom));
        assert_eq!(p.add(&b, "Everyday", "Work"), 2);
        b.edge = Edge::Top;
        assert_eq!(p.add(&b, "Everyday", "Games"), 3);
        // As the settings do it: what is changed now belongs to the new one.
        b.edge = Edge::Left;
        p.get_mut(2).unwrap().bar.edge = Edge::Top;
        p.choose(1, &mut b);
        assert_eq!((p.list.len(), p.now, b.edge), (3, Some(1), Edge::Bottom));
        (p, b)
    }

    #[test]
    fn every_profile_keeps_its_own_bar() {
        let (mut p, mut b) = three();
        p.choose(3, &mut b);
        assert_eq!(b.edge, Edge::Left);
        b.icon_size = 30.0;
        p.choose(2, &mut b);
        assert_eq!((b.edge, b.icon_size), (Edge::Top, 26.0));
        p.choose(3, &mut b);
        assert_eq!((b.edge, b.icon_size), (Edge::Left, 30.0), "as it was left");
        p.choose(99, &mut b);
        assert_eq!((p.now, b.edge), (Some(3), Edge::Left));
    }
    #[test]
    fn one_that_takes_over_by_itself_gives_the_bar_back() {
        let (mut p, mut b) = three();
        p.follow(Some(2), 0, &mut b);
        assert_eq!((p.now, b.edge), (Some(2), Edge::Top));
        // A game while it is time for work.
        p.follow(Some(3), 0, &mut b);
        assert_eq!((p.now, b.edge), (Some(3), Edge::Left));
        p.follow(Some(2), 0, &mut b);
        assert_eq!(p.now, Some(2));
        p.follow(None, 0, &mut b);
        assert_eq!((p.now, p.back.len(), b.edge), (Some(1), 0, Edge::Bottom));
        // Work ends before the game does.
        p.follow(Some(2), 0, &mut b);
        p.follow(Some(3), 0, &mut b);
        p.follow(None, 0, &mut b);
        assert_eq!((p.now, p.back.len()), (Some(1), 0));
        // One right after the other, day after day.
        for _ in 0..5 {
            for w in [Some(2), Some(3), Some(2)] {
                p.follow(w, 0, &mut b);
                assert!(p.now == w && p.back.len() < 3);
            }
        }
    }
    #[test]
    fn a_choice_of_the_user_stays() {
        let (mut p, mut b) = three();
        p.follow(Some(2), 0, &mut b);
        p.choose(1, &mut b);
        p.follow(Some(2), 0, &mut b);
        assert_eq!(p.now, Some(1), "it is still time for work, but nothing new has happened");
        // A game in between does not change that.
        p.follow(Some(3), 0, &mut b);
        assert_eq!(p.now, Some(3));
        p.follow(Some(2), 0, &mut b);
        assert_eq!(p.now, Some(1));
        p.follow(None, 0, &mut b);
        assert_eq!(p.now, Some(1));
        // Chosen before its time comes, it is not taken away afterwards.
        p.choose(2, &mut b);
        p.follow(Some(2), 0, &mut b);
        p.follow(None, 0, &mut b);
        assert_eq!(p.now, Some(2));
    }
    #[test]
    fn an_open_app_counts_more_than_the_time() {
        let (mut p, _) = three();
        p.get_mut(2).unwrap().when = When::Time;
        let g = p.get_mut(3).unwrap();
        (g.when, g.app) = (When::App, "game".into());
        let at = |p: &Profiles, app: &str, day: i64, h: u16| p.wanted(|a| a == app, MONDAY + day, h * 60).map(|w| w.0);
        assert_eq!((at(&p, "", 0, 8), at(&p, "", 0, 9), at(&p, "", 4, 16), at(&p, "", 4, 17), at(&p, "", 5, 12)), (None, Some(2), Some(2), None, None));
        assert_eq!((at(&p, "game", 0, 12), at(&p, "game", 6, 3)), (Some(3), Some(3)));
        // From Friday evening into Saturday.
        let w = p.get_mut(2).unwrap();
        (w.from, w.to) = (22 * 60, 2 * 60);
        assert_eq!((at(&p, "", 4, 23), at(&p, "", 5, 1), at(&p, "", 5, 2), at(&p, "", 5, 23), at(&p, "", 0, 1)), (Some(2), Some(2), None, None, None));
        p.get_mut(3).unwrap().app.clear();
        assert_eq!(p.wanted(|_| true, MONDAY + 5, 720), None, "no app has been chosen yet");
    }
    #[test]
    fn without_the_one_in_use_the_bar_is_another() {
        let (mut p, mut b) = three();
        p.follow(Some(3), 0, &mut b);
        p.remove(3, &mut b);
        assert_eq!((p.now, p.back.len(), p.asked, b.edge), (Some(1), 0, None, Edge::Bottom));
        p.remove(2, &mut b);
        p.remove(1, &mut b);
        assert_eq!((p, b.edge), (Profiles::default(), Edge::Bottom));
    }
    #[test]
    fn they_are_kept_with_the_settings() {
        let (p, b) = three();
        let c = Config { profiles: p, bar: b, ..Default::default() };
        assert_eq!(Config::parse(&c.text()), c);
        let c = Config::parse("[profiles]\nnow = 7\nasked = 8\n[[profiles.back]]\nnow = 8\n[[profiles.list]]\nid = 3\nto = 9999\n[[profiles.list]]\nid = 3\n");
        assert_eq!((c.profiles.now, c.profiles.back.len(), c.profiles.list.len(), c.profiles.list[0].to), (Some(3), 0, 1, 1439));
    }
    #[test]
    fn hours_are_read_the_way_people_write_them() {
        let h = |a: u16, b: u16| Some((a * 60, b * 60));
        for t in ["9-17", "9:00 – 17:00", "09.00 to 17.00", "9 am - 5 pm", "9AM–5:00 PM", "9h00 17h00"] {
            assert_eq!(hours(t), h(9, 17), "{t}");
        }
        assert_eq!((hours("22:30-2"), hours("12 am - 12 pm"), hours("18-24")), (Some((1350, 120)), Some((0, 720)), Some((1080, 0))));
        for t in ["", "9", "17-17", "25-26", "9:75-10", "1-2-3", "13 pm - 2", "99999999-3"] {
            assert_eq!(hours(t), None, "{t}");
        }
    }
    /// What is in use on that day at that time, with these apps open.
    fn look(p: &mut Profiles, b: &mut Bar, open: &str, day: i64, h: u16, m: u16) -> u32 {
        let (id, day) = p.wanted(|a| a == open, MONDAY + day, h * 60 + m).map_or((None, 0), |w| (Some(w.0), w.1));
        p.follow(id, day, b);
        p.now.unwrap()
    }
    /// Work from Monday to Friday, 9 to 5, and Games with a game.
    fn week() -> (Profiles, Bar) {
        let (mut p, b) = three();
        p.get_mut(2).unwrap().when = When::Time;
        let g = p.get_mut(3).unwrap();
        (g.when, g.app) = (When::App, "game".into());
        (p, b)
    }
    #[test]
    fn a_new_day_is_a_new_beginning() {
        let (mut p, mut b) = week();
        assert_eq!(look(&mut p, &mut b, "", 0, 9, 0), 2);
        p.choose(1, &mut b);
        // The computer starts again on the same day, and is off from 16:30 until the next morning.
        assert_eq!(look(&mut p, &mut b, "", 0, 15, 0), 1);
        assert_eq!(look(&mut p, &mut b, "", 1, 9, 30), 2);
        assert_eq!(look(&mut p, &mut b, "", 1, 17, 0), 1);
        // The same with a game in between that goes on until the next day.
        look(&mut p, &mut b, "", 2, 9, 0);
        p.choose(1, &mut b);
        assert_eq!(look(&mut p, &mut b, "game", 2, 16, 0), 3);
        assert_eq!(look(&mut p, &mut b, "", 3, 10, 0), 2);
        assert_eq!(look(&mut p, &mut b, "", 3, 17, 0), 1);
        // A night that began yesterday is still the same one.
        let w = p.get_mut(2).unwrap();
        (w.from, w.to) = (22 * 60, 6 * 60);
        assert_eq!(look(&mut p, &mut b, "", 3, 23, 0), 2);
        p.choose(1, &mut b);
        assert_eq!(look(&mut p, &mut b, "", 4, 1, 0), 1);
        assert_eq!(look(&mut p, &mut b, "", 4, 22, 0), 2);
        for d in 7..30 {
            look(&mut p, &mut b, "game", d, 1, 0);
            look(&mut p, &mut b, "", d, 2, 0);
            assert!(p.back.len() < 3);
        }
    }
    #[test]
    fn when_all_is_over_the_choice_of_the_user_is_back() {
        let (mut p, mut b) = week();
        look(&mut p, &mut b, "", 0, 9, 0);
        p.choose(1, &mut b);
        assert_eq!(look(&mut p, &mut b, "game", 0, 16, 0), 3);
        assert_eq!((look(&mut p, &mut b, "", 0, 18, 0), p.back.len()), (1, 0), "work has ended in the meantime");
    }
    #[test]
    fn a_short_time_counts_more_than_the_long_one_around_it() {
        let (mut p, mut b) = week();
        let l = p.get_mut(3).unwrap();
        (l.when, l.from, l.to) = (When::Time, 720, 780);
        assert_eq!([(9, 0), (12, 0), (13, 0), (17, 0)].map(|(h, m)| look(&mut p, &mut b, "", 0, h, m)), [2, 3, 2, 1]);
        // Of two that are equally long, the one that has begun last.
        let l = p.get_mut(3).unwrap();
        (l.from, l.to) = (600, 1080);
        assert_eq!([9, 10, 17, 18].map(|h| look(&mut p, &mut b, "", 1, h, 0)), [2, 3, 3, 1]);
        // From midnight to midnight is the whole day.
        let l = p.get_mut(3).unwrap();
        (l.from, l.to, l.days) = (0, 0, Days::Weekend);
        assert_eq!([(4, 23), (5, 0), (6, 23), (7, 0)].map(|(d, h)| look(&mut p, &mut b, "", d, h, 0)), [1, 3, 3, 1]);
    }
    #[test]
    fn hours_in_other_ways_and_scripts() {
        let h = |a: u16, b: u16| Some((a * 60, b * 60));
        for t in [
            "9-5",
            "9:00-5:00",
            "9 am - 5",
            "9:00 a.m. - 5:00 p.m.",
            "9:00 A. M. – 5:00 P. M.",
            "٩:٠٠ – ١٧:٠٠",
            "９：００－１７：００",
            "0900-1700",
            "上午9:00 – 下午5:00",
            "午前9:00～午後5:00",
            "오전 9:00 – 오후 5:00",
            "9:00 ص – 5:00 م",
        ] {
            assert_eq!(hours(t), h(9, 17), "{t}");
        }
        for t in ["0-24", "0:00 – 24:00", "0:00 – 0:00", "12:00 AM – 12:00 AM"] {
            assert_eq!(hours(t), Some((0, 0)), "{t}");
        }
        assert_eq!((hours("9-9"), hours("6:30-3"), hours("8:00 – 02:00"), hours("22-6"), hours("9 am - 5 am")), (h(9, 21), Some((390, 900)), h(8, 2), h(22, 6), h(9, 5)));
        assert_eq!((hours("930-1730"), hours("2500-3"), hours("0:00 PM - 3")), (Some((570, 1050)), None, None));
    }
}
