//! Sticky notes as a file to take along to another computer: a text anybody can read, with the pictures in it.
use crate::stickies::{Sticky, PICTURES};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A file is no larger than that, or nobody could read it again.
pub const LARGEST: usize = 400 << 20;

#[derive(Default, Serialize, Deserialize)]
pub struct Parcel {
    pub notes: Vec<Sticky>,
    /// By name, as text.
    #[serde(default)]
    pictures: BTreeMap<String, String>,
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub(crate) fn as_text(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        (0..4).for_each(|i| s.push(if i <= c.len() { LETTERS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' }));
    }
    s
}
/// Spaces and line breaks in between mean nothing.
pub(crate) fn of_text(s: &str) -> Option<Vec<u8>> {
    const VALUES: [u8; 256] = {
        let (mut all, mut n) = ([255; 256], 0);
        while n < 64 {
            all[LETTERS[n] as usize] = n as u8;
            n += 1;
        }
        all
    };
    let mut v = Vec::with_capacity(s.len() / 4 * 3);
    let (mut n, mut bits) = (0u32, 0);
    for c in s.bytes().filter(|c| *c != b'=' && !c.is_ascii_whitespace()) {
        let six = VALUES[c as usize];
        if six == 255 {
            return None;
        }
        n = n << 6 | six as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            v.push((n >> bits) as u8);
            n &= (1 << bits) - 1;
        }
    }
    Some(v)
}

impl Parcel {
    /// `picture`: what is in the one of that name. `room`: how much all of them may take as text. Tells how many had no room.
    pub fn new(notes: Vec<Sticky>, room: usize, picture: impl Fn(&str) -> Option<Vec<u8>>) -> (Parcel, usize) {
        let (mut pictures, mut taken, mut left) = (BTreeMap::new(), 0, vec![]);
        for p in notes.iter().flat_map(|s| &s.pics) {
            if pictures.contains_key(p) || left.contains(p) {
                continue;
            }
            let Some(b) = picture(p) else { continue };
            if taken + b.len().div_ceil(3) * 4 > room {
                left.push(p.clone());
                continue;
            }
            let t = as_text(&b);
            taken += t.len();
            pictures.insert(p.clone(), t);
        }
        (Parcel { notes, pictures }, left.len())
    }
    pub fn text(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
    /// `None`: this is no such file.
    pub fn read(text: &str) -> Option<Parcel> {
        serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
    }
    /// The notes, once their pictures are where they belong. `keep` puts one away and tells its name there; what is no picture is left out.
    pub fn unpack(self, keep: impl Fn(Vec<u8>) -> Option<String>) -> Vec<Sticky> {
        let mut names: BTreeMap<String, Option<String>> = BTreeMap::new();
        let mut notes = self.notes;
        for s in &mut notes {
            s.pics.truncate(PICTURES);
            s.pics = std::mem::take(&mut s.pics).into_iter().filter_map(|p| names.entry(p.clone()).or_insert_with(|| self.pictures.get(&p).and_then(|t| of_text(t)).and_then(&keep)).clone()).collect();
        }
        notes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bytes_are_text_and_back() {
        assert_eq!(["", "f", "fo", "foo", "foob"].map(|s| as_text(s.as_bytes())), ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg=="]);
        let all: Vec<u8> = (0..=255).collect();
        for n in 0..256 {
            assert_eq!(of_text(&as_text(&all[..n])).unwrap(), all[..n]);
        }
        assert_eq!((of_text("Zm9*"), of_text("Zm9é"), of_text("Zm\r\n 9v")), (None, None, Some(b"foo".to_vec())));
    }
    #[test]
    fn notes_travel_with_their_pictures() {
        let of = |text: &str, pics: &[&str]| Sticky { text: text.into(), pics: pics.iter().map(|p| p.to_string()).collect(), ..Default::default() };
        let p = Parcel::new(vec![of("Boat", &["one", "lost"]), of("Tea", &["one"])], 100, |p| (p == "one").then(|| vec![1, 2, 3]));
        assert_eq!(p.1, 0, "one that is lost anyway has not been left out");
        let back = Parcel::read(&p.0.text()).unwrap().unpack(|b| (b == [1, 2, 3]).then(|| "here".into()));
        assert_eq!(back, [of("Boat", &["here"]), of("Tea", &["here"])]);
        for bad in ["", "{}", "[1]", "{\"notes\": 4}", "Boat"] {
            assert!(Parcel::read(bad).is_none(), "{bad}");
        }
        // There is room for two of these.
        let (p, left) = Parcel::new(vec![of("Boat", &["a", "b"]), of("Tea", &["b", "c"])], 17, |_| Some(vec![7; 6]));
        assert_eq!((p.pictures.keys().cloned().collect::<Vec<_>>(), left, p.notes.len()), (vec!["a".to_string(), "b".into()], 1, 2));
        // Somebody has changed it by hand.
        assert_eq!(Parcel::read("\u{feff}{\"notes\":[{\"text\":\"Tea\",\"pics\":[\"x\"]}]}").unwrap().unpack(|_| None), [of("Tea", &[])]);
    }
}
