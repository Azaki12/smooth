//! Saved window layouts: which apps are open, and where. Places are parts of a screen, so they also fit another one.
use crate::Rect;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub app: String,
    /// The name Windows gives the screen.
    pub screen: String,
    /// Of the space for windows on it: 0 is the left or top edge, 1 the other one.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub maximized: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub id: u32,
    pub name: String,
    /// From front to back.
    pub places: Vec<Place>,
}

impl Place {
    pub fn of(app: &str, screen: &str, area: Rect, r: Rect, maximized: bool) -> Place {
        let (w, h) = (area.w.max(1.0), area.h.max(1.0));
        Place { app: app.into(), screen: screen.into(), x: (r.x - area.x) / w, y: (r.y - area.y) / h, w: r.w / w, h: r.h / h, maximized }
    }
    /// Where that is on a screen with this space. All of it can be seen, and it is never too small to find.
    pub fn on(&self, area: Rect) -> Rect {
        let good = |v: f32, or: f32| if v.is_finite() { v } else { or };
        let size = |part: f32, all: f32, least: f32| (good(part, 0.5) * all).clamp(least.min(all), all).round();
        let (w, h) = (size(self.w, area.w, 200.0), size(self.h, area.h, 120.0));
        let at = |part: f32, from: f32, all: f32, size: f32| (from + good(part, 0.0) * all).clamp(from, from + all - size).round();
        crate::rect(at(self.x, area.x, area.w, w), at(self.y, area.y, area.h, h), w, h)
    }
}

/// Which open window goes to which place. Each is used once, and `used` ones not at all. One that is `there` already stays, or two
/// windows of an app would change places.
pub fn assign(places: &[Place], open: &[(isize, String)], used: &HashSet<isize>, there: impl Fn(&Place, isize) -> bool) -> Vec<Option<isize>> {
    let mut used = used.clone();
    let mut stays = |p: &Place| {
        let h = open.iter().find(|(h, app)| *app == p.app && !used.contains(h) && there(p, *h)).map(|x| x.0);
        used.extend(h);
        h
    };
    let stay: Vec<Option<isize>> = places.iter().map(&mut stays).collect();
    let mut next = |p: &Place| {
        let h = open.iter().find(|(h, app)| *app == p.app && !used.contains(h)).map(|x| x.0);
        used.extend(h);
        h
    };
    places.iter().zip(stay).map(|(p, h)| h.or_else(|| next(p))).collect()
}
pub fn free_id(all: &[Layout]) -> u32 {
    all.iter().map(|l| l.id).max().unwrap_or(0) + 1
}
pub fn repair(all: &mut Vec<Layout>) {
    let mut seen = HashSet::new();
    all.retain(|l| seen.insert(l.id) && !l.places.is_empty());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rect;

    #[test]
    fn a_window_comes_back_to_the_same_pixels() {
        let area = rect(-1920.0, 40.0, 1920.0, 1040.0);
        for r in [rect(-1920.0, 40.0, 960.0, 1040.0), rect(-1511.0, 97.0, 1003.0, 701.0), rect(-201.0, 879.0, 201.0, 201.0)] {
            assert_eq!(Place::of("a", "one", area, r, false).on(area), r);
        }
    }
    #[test]
    fn on_another_screen_it_takes_the_same_part_of_it() {
        let p = Place::of("a", "one", rect(0.0, 0.0, 3840.0, 2100.0), rect(1920.0, 0.0, 1920.0, 2100.0), false);
        assert_eq!(p.on(rect(100.0, 0.0, 1366.0, 728.0)), rect(783.0, 0.0, 683.0, 728.0));
        // What hung over the edge, was tiny, or was written by hand is all there to be seen.
        let area = rect(0.0, 0.0, 1000.0, 800.0);
        assert_eq!(Place { x: 0.9, y: -0.5, w: 0.5, h: 0.01, ..Default::default() }.on(area), rect(500.0, 0.0, 500.0, 120.0));
        assert_eq!(Place { x: f32::NAN, w: f32::INFINITY, h: 9.0, ..Default::default() }.on(area), rect(0.0, 0.0, 500.0, 800.0));
    }
    #[test]
    fn every_window_gets_one_place() {
        let places: Vec<Place> = ["web", "notes", "web", "music"].map(|a| Place { app: a.into(), ..Default::default() }).into();
        let open = [(1, "web".to_string()), (2, "mail".into()), (3, "web".into()), (4, "web".into()), (5, "notes".into())];
        assert_eq!(assign(&places, &open, &HashSet::new(), |_, _| false), [Some(1), Some(5), Some(3), None]);
        assert_eq!(assign(&places, &open, &HashSet::from([1, 5]), |_, _| false), [Some(3), None, Some(4), None]);
        let there = |p: &Place, h: isize| std::ptr::eq(p, &places[2]) && h == 1;
        assert_eq!(assign(&places, &open, &HashSet::new(), there), [Some(3), Some(5), Some(1), None], "the one that is in its place stays there");
    }
}
