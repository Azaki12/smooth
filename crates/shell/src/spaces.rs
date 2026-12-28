//! Profiles of the bar that come by themselves, and window layouts: saving where everything is, and bringing it back.
use crate::app::{App, Tick};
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
}

impl App {
    /// Another profile takes over when its time has come or its app is open.
    pub fn follow_profile(&mut self) {
        // Before the apps are known, an open one could be taken for a closed one.
        if self.desk() || self.st.apps.is_empty() || self.st.cfg.profiles.list.is_empty() {
            return;
        }
        if self.st.arranging {
            return self.after(Tick::Profile, 3000);
        }
        let now = util::local_now();
        let minute = (now.rem_euclid(86400) / 60) as u16;
        let open: HashSet<&String> = self.st.owner.values().collect();
        let p = &self.st.cfg.profiles;
        let wanted = p.wanted(|a| open.contains(&a.to_string()), smooth_core::date::Date::of(now).weekday(), minute);
        if wanted != p.asked {
            self.set(|c| c.profiles.follow(wanted, &mut c.bar));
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
    pub fn bring_layout(&mut self, id: u32) {
        let Some(l) = self.st.cfg.windows.layouts.iter().find(|l| l.id == id).cloned() else { return };
        if !self.desk() {
            self.close(false);
        }
        // Automatic checks leave the windows of the user alone.
        if self.run.hands_off {
            return;
        }
        self.bringing = Some(Bringing { given: vec![None; l.places.len()], places: l.places, since: Instant::now(), stuck: HashSet::new() });
        let missing = self.give();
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
        let open: Vec<(isize, String)> = self.st.wins.iter().filter_map(|w| Some((w.hwnd, self.st.owner.get(&w.hwnd)?.clone()))).collect();
        let used: HashSet<isize> = b.given.iter().flatten().map(|g| g.0).collect();
        let free: Vec<usize> = (0..b.places.len()).filter(|i| b.given[*i].is_none()).collect();
        let wanted: Vec<Place> = free.iter().map(|i| b.places[*i].clone()).collect();
        for (i, h) in free.into_iter().zip(assign(&wanted, &open, &used, there)) {
            b.given[i] = h.map(|h| (h, Instant::now()));
        }
        for (i, p) in b.places.iter().enumerate() {
            let Some((h, _)) = b.given[i].filter(|g| g.1.elapsed() < SETTLES) else { continue };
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
        let missing = self.give();
        let Some(b) = &self.bringing else { return };
        let settled = b.given.iter().flatten().all(|g| g.1.elapsed() > SETTLES);
        if settled && (missing.is_empty() || b.since.elapsed() > PATIENCE) {
            let mut names: Vec<String> = missing.iter().chain(b.stuck.iter().map(|i| &b.places[*i].app)).map(|a| self.st.app_name(a)).collect();
            names.sort();
            names.dedup();
            self.bringing = None;
            if !names.is_empty() {
                self.say(tr("Not everything came back"), &names.join(", "));
            }
            return;
        }
        self.after(Tick::Bring, 400);
    }
}
