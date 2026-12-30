//! Sticky notes: a text and a colour each.
use serde::{Deserialize, Serialize};

pub const COLOURS: [u32; 6] = [0xf2c14e, 0x6fbf73, 0x5b9bf3, 0xa97bf0, 0xec6fa6, 0x9aa3b2];
/// Nobody finds anything among more.
pub const MOST: usize = 60;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sticky {
    pub id: u32,
    pub text: String,
    pub colour: u8,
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
    /// A new one, unless there is an empty one already. It has another colour than the one before it.
    pub fn add(&mut self) -> Option<u32> {
        if let Some(s) = self.all.iter().find(|s| s.text.trim().is_empty()) {
            return Some(s.id);
        }
        if self.all.len() >= MOST {
            return None;
        }
        let id = self.all.iter().map(|s| s.id).chain(self.thrown.iter().map(|t| t.1.id)).max().unwrap_or(0) + 1;
        let colour = self.all.first().map_or(0, |s| (s.colour + 1) % COLOURS.len() as u8);
        self.all.insert(0, Sticky { id, text: String::new(), colour });
        Some(id)
    }
    pub fn write(&mut self, id: u32, text: &str) -> bool {
        let Some(s) = self.all.iter_mut().find(|s| s.id == id).filter(|s| s.text != text) else { return false };
        s.text = text.into();
        true
    }
    pub fn recolour(&mut self, id: u32) {
        self.all.iter_mut().filter(|s| s.id == id).for_each(|s| s.colour = (s.colour + 1) % COLOURS.len() as u8);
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn they_come_and_go_and_come_back() {
        let mut s = Stickies::default();
        let a = s.add().unwrap();
        assert_eq!(s.add(), Some(a), "one empty note is enough");
        assert!(s.write(a, "milk") && !s.write(a, "milk") && !s.write(99, "x"));
        let b = s.add().unwrap();
        assert_ne!(s.get(a).unwrap().colour, s.get(b).unwrap().colour);
        s.throw(b);
        assert!(!s.can_put_back(), "it was empty");
        s.throw(a);
        assert!(s.all.is_empty() && s.can_put_back());
        let c = s.add().unwrap();
        assert_ne!(a, c, "that number is still taken");
        s.write(c, "eggs");
        assert_eq!(s.put_back(), Some(a));
        assert_eq!((s.all[0].text.as_str(), s.can_put_back()), ("milk", false));
        for _ in 0..COLOURS.len() {
            s.recolour(a);
        }
        assert_eq!(s.get(a).unwrap().colour, 0);
        for n in 0..2 * MOST {
            s.add().map(|id| s.write(id, &n.to_string()));
        }
        assert_eq!((s.all.len(), s.add()), (MOST, None));
    }
    #[test]
    fn nothing_is_lost_when_they_are_read_late_or_written_twice() {
        let mut old = Stickies::default();
        let id = old.add().unwrap();
        old.write(id, "old");
        let mut new = Stickies::default();
        let id = new.add().unwrap();
        new.write(id, "new");
        new.after(old.clone());
        assert_eq!(new.all.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["new", "old"]);
        assert_ne!(new.all[0].id, new.all[1].id);
        let mut twice = Stickies { all: vec![old.all[0].clone(), Sticky { colour: 200, ..old.all[0].clone() }], thrown: None };
        twice.repair();
        assert!(twice.all[0].id != twice.all[1].id && (twice.all[1].colour as usize) < COLOURS.len());
        let kept: Stickies = serde_json::from_str(&serde_json::to_string(&new).unwrap()).unwrap();
        assert_eq!(kept, new);
    }
}
