//! What there is to say about headsets, mice and the like: whose battery runs low, and which one has gone or is back.
use std::collections::HashMap;

/// Percent.
const LOW: [u8; 2] = [20, 10];

pub struct Seen<'a> {
    pub name: &'a str,
    pub connected: bool,
    pub battery: Option<u8>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Low(String, u8),
    Gone(String),
    Back(String),
}
#[derive(Default)]
pub struct Watch {
    connected: HashMap<String, bool>,
    /// The mark each of them was under when it was last said.
    told: HashMap<String, u8>,
}
impl Watch {
    /// `come_and_go`: that is wanted too. `quiet`: now is not the time; a low battery is said later.
    pub fn look(&mut self, all: &[Seen], come_and_go: bool, quiet: bool) -> Vec<News> {
        let mut out = vec![];
        // Two of one name are one thing to whoever reads it: it is there as long as one of them is.
        let mut one: Vec<Seen> = vec![];
        for d in all {
            match one.iter_mut().find(|o| o.name == d.name) {
                Some(o) => {
                    let low = [(o.connected, o.battery), (d.connected, d.battery)].into_iter().filter(|x| x.0).filter_map(|x| x.1).min();
                    (o.connected, o.battery) = (o.connected || d.connected, low);
                }
                None => one.push(Seen { ..*d }),
            }
        }
        for d in &one {
            let was = self.connected.insert(d.name.into(), d.connected);
            if come_and_go && !quiet && was.is_some_and(|w| w != d.connected) {
                out.push(if d.connected { News::Back(d.name.into()) } else { News::Gone(d.name.into()) });
            }
            let Some(level) = d.battery.filter(|_| d.connected) else { continue };
            // Charged again. A little more than the mark, or it would be said twice.
            if level > LOW[0] + 5 {
                self.told.remove(d.name);
            }
            let Some(mark) = LOW.into_iter().rfind(|m| level <= *m) else { continue };
            if !quiet && self.told.get(d.name).is_none_or(|t| mark < *t) {
                self.told.insert(d.name.into(), mark);
                out.push(News::Low(d.name.into(), level));
            }
        }
        out
    }
    /// The radio is off: that they are all gone is no news, and neither that they are back.
    pub fn off(&mut self) {
        self.connected.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mouse(connected: bool, battery: Option<u8>) -> [Seen<'static>; 1] {
        [Seen { name: "Mouse", connected, battery }]
    }
    #[test]
    fn a_low_battery_is_said_at_each_mark_once() {
        let mut w = Watch::default();
        let mut at = |level| w.look(&mouse(true, Some(level)), false, false);
        assert!(at(60).is_empty() && at(21).is_empty());
        assert_eq!(at(20), [News::Low("Mouse".into(), 20)]);
        assert!(at(18).is_empty() && at(22).is_empty() && at(19).is_empty(), "it wavers");
        assert_eq!(at(9), [News::Low("Mouse".into(), 9)]);
        assert!(at(5).is_empty() && at(100).is_empty());
        assert_eq!(at(8), [News::Low("Mouse".into(), 8)], "charged in between, once is enough for both marks");
        assert!(at(7).is_empty());
    }
    #[test]
    fn two_of_one_name() {
        let mut w = Watch::default();
        let pad = |connected, battery| Seen { name: "Pad", connected, battery };
        for _ in 0..5 {
            assert!(w.look(&[pad(true, None), pad(false, Some(3))], true, false).is_empty(), "one of them is on, all the time");
        }
        assert!(w.look(&[pad(true, None), pad(true, Some(50))], true, false).is_empty());
        assert_eq!(w.look(&[pad(true, Some(60)), pad(true, Some(15))], true, false), [News::Low("Pad".into(), 15)]);
        assert_eq!(w.look(&[pad(false, None), pad(false, None)], true, false), [News::Gone("Pad".into())]);
        assert_eq!(w.look(&[pad(false, None), pad(true, None)], true, false), [News::Back("Pad".into())]);
    }
    #[test]
    fn it_waits_while_nobody_wants_to_hear() {
        let mut w = Watch::default();
        assert!(w.look(&mouse(true, Some(15)), true, true).is_empty());
        assert_eq!(w.look(&mouse(true, Some(15)), true, false), [News::Low("Mouse".into(), 15)]);
        assert!(w.look(&mouse(false, Some(5)), true, true).is_empty());
        assert!(w.look(&mouse(false, Some(5)), true, false).is_empty(), "that it went is old by now, and its level too");
    }
    #[test]
    fn coming_and_going_is_said_if_that_is_wanted() {
        let mut w = Watch::default();
        assert!(w.look(&mouse(true, None), true, false).is_empty(), "it was there all along");
        assert_eq!(w.look(&mouse(false, None), true, false), [News::Gone("Mouse".into())]);
        assert_eq!(w.look(&mouse(true, None), true, false), [News::Back("Mouse".into())]);
        assert!(w.look(&mouse(false, None), false, false).is_empty());
        w.off();
        assert!(w.look(&mouse(true, None), true, false).is_empty());
    }
}
