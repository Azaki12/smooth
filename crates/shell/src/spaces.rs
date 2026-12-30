//! Profiles of the bar that come by themselves, and window layouts: saving where everything is, and bringing it back.
use crate::app::{owners, App, Tick};
use crate::input::Grab;
use smooth_core::date::Date;
use smooth_core::i18n::tr;
use smooth_core::layouts::{assign, free_id, Layout, Place};
use smooth_platform::{apps, util, wins};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// Programs take their time to start, and some put their window somewhere else once more when they have.
const PATIENCE: Duration = Duration::from_secs(25);
const SETTLES: Duration = Duration::from_millis(2500);

/// A layout that is on its way.
pub struct Bringing {
    places: Vec<Place>,
    /// The window for each place, and when it was found.
    given: Vec<Option<(isize, Instant)>>,
    since: Instant,
    /// Those Windows does not let us move.
    stuck: HashSet<usize>,
    /// The apps that had to be started for it.
    started: HashSet<String>,
    /// Places that have had their window for a while, whatever came of it.
    had: HashSet<usize>,
    /// Both of a pair are to be seen, whatever lies over them.
    front: bool,
}
impl Bringing {
    fn new(places: Vec<Place>) -> Bringing {
        Bringing { given: vec![None; places.len()], places, since: Instant::now(), stuck: HashSet::new(), started: HashSet::new(), had: HashSet::new(), front: false }
    }
    /// Many programs show a picture while they load. When that is gone, its place is there for the real window.
    fn free(&mut self, open: impl Fn(isize) -> bool, now: Instant) {
        for (i, g) in self.given.iter_mut().enumerate() {
            let Some((h, at)) = *g else { continue };
            if now - at > SETTLES {
                self.had.insert(i);
            }
            if !open(h) && self.started.contains(&self.places[i].app) {
                *g = None;
                self.stuck.remove(&i);
            }
        }
    }
    /// Whether nothing more is to come. Until then the windows of started programs may still change.
    fn done(&self, now: Instant) -> bool {
        let settled = self.given.iter().flatten().all(|g| now - g.1 > SETTLES);
        settled && (now - self.since > PATIENCE || self.started.is_empty() && self.given.iter().all(Option::is_some))
    }
    /// The apps that are not where they should be.
    fn astray(&self) -> Vec<&String> {
        let gone = |i: &usize| self.given[*i].is_none() && !self.had.contains(i);
        (0..self.places.len()).filter(|i| gone(i) || self.stuck.contains(i)).map(|i| &self.places[i].app).collect()
    }
}

impl App {
    /// Another profile takes over when its time has come or its app is open.
    pub fn follow_profile(&mut self) {
        // Before the apps are known, an open one could be taken for a closed one.
        if self.desk() || self.st.apps.is_empty() || self.st.cfg.profiles.list.is_empty() {
            return;
        }
        // What is on the pointer belongs to the bar as it is.
        if self.st.arranging || !matches!(self.grab, Grab::None) {
            return self.after(Tick::Profile, 1000);
        }
        let now = util::local_now();
        let minute = (now.rem_euclid(86400) / 60) as u16;
        let p = &self.st.cfg.profiles;
        // On another desktop an app is still open. Those are only looked for if it makes a difference.
        let elsewhere = std::cell::LazyCell::new(|| owners(&self.st, &self.lister.elsewhere()));
        let open = |a: &str| self.st.owner.values().any(|o| o == a) || elsewhere.values().any(|o| o == a);
        let (wanted, day) = p.wanted(open, Date::of(now).days(), minute).unzip();
        let day = day.unwrap_or(0);
        if (wanted, day) != (p.asked, p.day) {
            self.set(|c| c.profiles.follow(wanted, day, &mut c.bar));
        }
    }

    /// Where every window is that can be seen, from front to back.
    fn places(&mut self) -> Vec<Place> {
        self.windows();
        let own = std::env::current_exe().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default();
        let screens = util::monitors();
        let place = |w: &wins::Win| {
            let (app, screen) = (self.st.owner.get(&w.hwnd)?, screens.iter().find(|m| m.id == w.monitor)?);
            let (r, max) = wins::seen(w.hwnd)?;
            Some(Place::of(app, &screen.name, wins::space(w.monitor)?, r, max))
        };
        self.st.wins.iter().filter(|w| w.exe.to_lowercase() != own).filter_map(place).collect()
    }
    pub fn save_layout(&mut self, id: Option<u32>) {
        let places = self.places();
        if places.is_empty() {
            return self.say(tr("No window is open"), "");
        }
        let all = &self.st.cfg.windows.layouts;
        let id = id.unwrap_or_else(|| free_id(all));
        let name = all.iter().find(|l| l.id == id).map_or_else(|| tr("Layout {}").replace("{}", &id.to_string()), |l| l.name.clone());
        let new = Layout { id, name: name.clone(), places };
        self.set(|c| match c.windows.layouts.iter_mut().find(|l| l.id == id) {
            Some(l) => *l = new,
            None => c.windows.layouts.push(new),
        });
        self.say(tr("The windows are saved"), &name);
    }
    /// Two apps side by side on that screen, one above the other if it stands upright.
    pub fn bring_pair(&mut self, key: &str, monitor: isize) {
        let Some(f) = self.st.cfg.bar.folder(key).filter(|f| f.is_pair()) else { return };
        let screens = util::monitors();
        let Some(m) = screens.iter().find(|m| m.id == monitor).or(screens.first()) else { return };
        let halves = smooth_core::snap::splits(m.h > m.w)[0].clone();
        let place = |(app, p): (&String, smooth_core::Rect)| Place { app: app.clone(), screen: m.name.clone(), x: p.x, y: p.y, w: p.w, h: p.h, maximized: false };
        let places = f.apps.iter().zip(halves).map(place).collect();
        self.bring_places(places, true);
    }
    pub fn bring_layout(&mut self, id: u32) {
        let Some(l) = self.st.cfg.windows.layouts.iter().find(|l| l.id == id).cloned() else { return };
        self.bring_places(l.places, false);
    }
    fn bring_places(&mut self, places: Vec<Place>, front: bool) {
        if !self.desk() {
            self.close(false);
        }
        // Automatic checks leave the windows of the user alone.
        if self.run.hands_off {
            return;
        }
        self.bringing = Some(Bringing { front, ..Bringing::new(places) });
        let missing = self.give();
        if let Some(b) = &mut self.bringing {
            b.started = missing.iter().cloned().collect();
        }
        for app in missing {
            self.starts(&app);
            util::thread("launch", move || {
                apps::launch(&app, false);
            });
        }
        self.after(Tick::Bring, 400);
    }
    /// Give every place a window as far as there are any, and put them there. Returns whose windows are still missing.
    fn give(&mut self) -> Vec<String> {
        let Some(mut b) = self.bringing.take() else { return vec![] };
        self.windows();
        let screens = util::monitors();
        let main = screens.iter().find(|m| m.primary).or(screens.first());
        let target = |p: &Place| {
            let m = screens.iter().find(|m| m.name == p.screen).or(main)?.id;
            Some((m, p.on(wins::space(m)?)))
        };
        let there = |p: &Place, h: isize| {
            let near = |a: f32, b: f32| (a - b).abs() < 3.0;
            let same = |r: smooth_core::Rect, t: smooth_core::Rect| near(r.x, t.x) && near(r.y, t.y) && near(r.w, t.w) && near(r.h, t.h);
            target(p).zip(wins::seen(h)).is_some_and(|((m, t), (r, max))| util::monitor_of(h) == m && max == p.maximized && (max || same(r, t)))
        };
        let mut open: Vec<(isize, String)> = self.st.wins.iter().filter_map(|w| Some((w.hwnd, self.st.owner.get(&w.hwnd)?.clone()))).collect();
        // One that is on another desktop is better than a second one.
        open.extend(owners(&self.st, &self.lister.elsewhere()));
        let is_open = |h: isize| open.iter().any(|o| o.0 == h);
        b.free(is_open, Instant::now());
        let used: HashSet<isize> = b.given.iter().flatten().map(|g| g.0).collect();
        let free: Vec<usize> = (0..b.places.len()).filter(|i| b.given[*i].is_none()).collect();
        let wanted: Vec<Place> = free.iter().map(|i| b.places[*i].clone()).collect();
        for (i, h) in free.into_iter().zip(assign(&wanted, &open, &used, there)).rev() {
            b.given[i] = h.map(|h| (h, Instant::now()));
            // The first one comes last, and has the keyboard.
            if let (true, Some(h)) = (b.front, h) {
                wins::activate(h);
            }
        }
        for (i, p) in b.places.iter().enumerate() {
            let Some((h, _)) = b.given[i].filter(|g| g.1.elapsed() < SETTLES && is_open(g.0)) else { continue };
            let Some((m, r)) = target(p) else { continue };
            if !wins::put(h, m, r, p.maximized) {
                b.stuck.insert(i);
            }
        }
        let missing = b.places.iter().zip(&b.given).filter(|x| x.1.is_none()).map(|x| x.0.app.clone()).collect();
        self.bringing = Some(b);
        missing
    }
    pub fn bring(&mut self) {
        self.give();
        let Some(b) = self.bringing.take_if(|b| b.done(Instant::now())) else {
            return if self.bringing.is_some() {
                self.after(Tick::Bring, 400)
            };
        };
        let names = |apps: Vec<&String>| {
            let mut names: Vec<String> = apps.into_iter().map(|a| self.st.app_name(a)).collect();
            names.sort();
            names.dedup();
            names.join(", ")
        };
        let astray = names(b.astray());
        let here = |h: isize| self.st.owner.contains_key(&h);
        let hidden = names(b.places.iter().zip(&b.given).filter(|x| x.1.is_some_and(|g| !here(g.0) && wins::exists(g.0))).map(|x| &x.0.app).collect());
        if !astray.is_empty() {
            self.say(tr("Not everything came back"), &astray);
        } else if !hidden.is_empty() {
            self.say(tr("On another desktop"), &hidden);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bringing(started: &[&str]) -> Bringing {
        let mut b = Bringing::new(["mail", "paint"].map(|a| Place { app: a.into(), ..Default::default() }).into());
        b.started = started.iter().map(|s| s.to_string()).collect();
        b
    }
    #[test]
    fn a_picture_shown_while_loading_does_not_keep_the_place() {
        let mut b = bringing(&["paint"]);
        let at = |ms| b.since + Duration::from_millis(ms);
        let (start, loaded, late, end) = (at(0), at(8000), at(11_000), at(25_100));
        b.given = vec![Some((1, start)), Some((2, start))];
        b.stuck.insert(1);
        assert!(!b.done(loaded), "a program that was started may still open its real window");
        b.free(|h| h == 1, loaded);
        assert_eq!((b.given[0].is_some(), b.given[1], b.stuck.len()), (true, None, 0));
        b.given[1] = Some((3, loaded));
        b.free(|_| true, late);
        assert!(b.given[1].is_some() && !b.done(late) && b.done(end) && b.astray().is_empty());
    }
    #[test]
    fn it_ends_once_nothing_more_can_come() {
        let mut b = bringing(&[]);
        let since = b.since;
        b.given = vec![Some((1, since)), Some((2, since))];
        assert!(!b.done(since + Duration::from_secs(1)) && b.done(since + Duration::from_secs(3)));
        // One that was open already and is closed by the user is not looked for again.
        b.free(|h| h == 1, since + Duration::from_secs(3));
        assert!(b.given[1].is_some() && b.astray().is_empty());
        // Never seen at all.
        let mut b = bringing(&["paint"]);
        b.given[0] = Some((1, since));
        assert!(!b.done(since + Duration::from_secs(20)) && b.done(since + Duration::from_secs(26)));
        assert_eq!(b.astray(), ["paint"]);
    }
}
