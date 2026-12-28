//! Several bars to change between: one for work, one for games. The one that is in use is the `bar` of the settings; what a profile
//! holds is how it was left the last time.
use crate::config::Bar;
use serde::{Deserialize, Serialize};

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
    fn due(&self, weekday: usize, minute: u16) -> bool {
        let yesterday = (weekday + 6) % 7;
        if self.from < self.to {
            self.days.has(weekday) && (self.from..self.to).contains(&minute)
        } else {
            self.days.has(weekday) && minute >= self.from || self.days.has(yesterday) && minute < self.to
        }
    }
}

/// What there was before a profile came by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Before {
    pub asked: Option<u32>,
    pub now: u32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profiles {
    /// The one whose bar this is.
    pub now: Option<u32>,
    /// What was wanted the last time anybody looked. Only when that changes something happens, so a choice of the user stays.
    pub asked: Option<u32>,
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
    /// Which one should be in use: an open app counts more than the time, and otherwise the first in the list.
    pub fn wanted(&self, open: impl Fn(&str) -> bool, weekday: usize, minute: u16) -> Option<u32> {
        let app = self.list.iter().find(|p| p.when == When::App && !p.app.is_empty() && open(&p.app));
        app.or_else(|| self.list.iter().find(|p| p.when == When::Time && p.due(weekday, minute))).map(|p| p.id)
    }
    fn take(&mut self, id: u32, bar: &mut Bar) {
        let Some(to) = self.get(id).map(|p| p.bar.clone()).filter(|_| self.now != Some(id)) else { return };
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
    pub fn follow(&mut self, wanted: Option<u32>, bar: &mut Bar) {
        if wanted == self.asked {
            return;
        }
        let was = std::mem::replace(&mut self.asked, wanted);
        if let Some(i) = self.back.iter().position(|b| b.asked == wanted) {
            let to = self.back[i].now;
            self.back.truncate(i);
            return self.take(to, bar);
        }
        if let (Some(id), Some(now)) = (wanted, self.now) {
            self.back.push(Before { asked: was, now });
            self.take(id, bar);
        }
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
        self.back.retain(|b| seen.contains(&b.now) && b.asked.is_none_or(|a| seen.contains(&a)));
        // The bar always belongs to one of them.
        self.now = self.now.or(self.list.first().map(|p| p.id));
    }
}

/// The digits a text begins with, which are taken off it.
fn number(rest: &mut &str) -> Option<u16> {
    let (n, after) = rest.split_at(rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len()));
    *rest = after;
    n.parse().ok()
}
/// `9:00 – 17:00`, `9-17`, `9 am to 5:30 pm`: from when until when, in minutes.
pub fn hours(text: &str) -> Option<(u16, u16)> {
    let text = text.to_lowercase();
    let mut out: Vec<u16> = vec![];
    let mut rest = text.as_str();
    while let Some(at) = rest.find(|c: char| c.is_ascii_digit()) {
        rest = &rest[at..];
        let mut hour = number(&mut rest)?;
        let mut minute = 0;
        if let Some(mut r) = rest.strip_prefix([':', '.', 'h']).filter(|r| r.starts_with(|c: char| c.is_ascii_digit())) {
            minute = number(&mut r)?;
            rest = r;
        }
        let half = rest.trim_start();
        if half.starts_with("am") || half.starts_with("pm") {
            if hour == 0 || hour > 12 {
                return None;
            }
            hour = hour % 12 + if half.starts_with("pm") { 12 } else { 0 };
        }
        if hour > 24 || minute > 59 || hour == 24 && minute > 0 {
            return None;
        }
        out.push(hour % 24 * 60 + minute);
    }
    match out[..] {
        [a, b] if a != b => Some((a, b)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Edge};

    fn bar(edge: Edge) -> Bar {
        Bar { edge, ..Default::default() }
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
        p.follow(Some(2), &mut b);
        assert_eq!((p.now, b.edge), (Some(2), Edge::Top));
        // A game while it is time for work.
        p.follow(Some(3), &mut b);
        assert_eq!((p.now, b.edge), (Some(3), Edge::Left));
        p.follow(Some(2), &mut b);
        assert_eq!(p.now, Some(2));
        p.follow(None, &mut b);
        assert_eq!((p.now, p.back.len(), b.edge), (Some(1), 0, Edge::Bottom));
        // Work ends before the game does.
        p.follow(Some(2), &mut b);
        p.follow(Some(3), &mut b);
        p.follow(None, &mut b);
        assert_eq!((p.now, p.back.len()), (Some(1), 0));
        // One right after the other, day after day.
        for _ in 0..5 {
            for w in [Some(2), Some(3), Some(2)] {
                p.follow(w, &mut b);
                assert!(p.now == w && p.back.len() < 3);
            }
        }
    }
    #[test]
    fn a_choice_of_the_user_stays() {
        let (mut p, mut b) = three();
        p.follow(Some(2), &mut b);
        p.choose(1, &mut b);
        p.follow(Some(2), &mut b);
        assert_eq!(p.now, Some(1), "it is still time for work, but nothing new has happened");
        // A game in between does not change that.
        p.follow(Some(3), &mut b);
        assert_eq!(p.now, Some(3));
        p.follow(Some(2), &mut b);
        assert_eq!(p.now, Some(1));
        p.follow(None, &mut b);
        assert_eq!(p.now, Some(1));
        // Chosen before its time comes, it is not taken away afterwards.
        p.choose(2, &mut b);
        p.follow(Some(2), &mut b);
        p.follow(None, &mut b);
        assert_eq!(p.now, Some(2));
    }
    #[test]
    fn an_open_app_counts_more_than_the_time() {
        let (mut p, _) = three();
        p.get_mut(2).unwrap().when = When::Time;
        let g = p.get_mut(3).unwrap();
        (g.when, g.app) = (When::App, "game".into());
        let at = |p: &Profiles, app: &str, day, h: u16| p.wanted(|a| a == app, day, h * 60);
        assert_eq!((at(&p, "", 0, 8), at(&p, "", 0, 9), at(&p, "", 4, 16), at(&p, "", 4, 17), at(&p, "", 5, 12)), (None, Some(2), Some(2), None, None));
        assert_eq!((at(&p, "game", 0, 12), at(&p, "game", 6, 3)), (Some(3), Some(3)));
        // From Friday evening into Saturday.
        let w = p.get_mut(2).unwrap();
        (w.from, w.to) = (22 * 60, 2 * 60);
        assert_eq!((at(&p, "", 4, 23), at(&p, "", 5, 1), at(&p, "", 5, 2), at(&p, "", 5, 23), at(&p, "", 0, 1)), (Some(2), Some(2), None, None, None));
        p.get_mut(3).unwrap().app.clear();
        assert_eq!(p.wanted(|_| true, 5, 720), None, "no app has been chosen yet");
    }
    #[test]
    fn without_the_one_in_use_the_bar_is_another() {
        let (mut p, mut b) = three();
        p.follow(Some(3), &mut b);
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
        for t in ["", "9", "9-9", "25-26", "9:75-10", "1-2-3", "13 pm - 2", "99999999-3"] {
            assert_eq!(hours(t), None, "{t}");
        }
    }
}
