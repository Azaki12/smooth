//! What is written in a picture, and choosing a part of it with the pointer.
use crate::Rect;

/// A word, and where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub at: Rect,
}
/// The words of a line, in the order they are read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub words: Vec<Word>,
}
impl Line {
    pub fn text(&self) -> String {
        say(self.words.iter().map(|w| w.text.as_str()))
    }
    /// All of the place it takes.
    pub fn at(&self) -> Rect {
        around(self.words.iter().map(|w| w.at))
    }
}
/// All of it, in points of the picture, and how large that is. A word is known by its number, counted over all lines.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Written {
    pub w: f32,
    pub h: f32,
    pub lines: Vec<Line>,
}

fn around(all: impl Iterator<Item = Rect>) -> Rect {
    all.reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        crate::rect(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
    })
    .unwrap_or_default()
}
/// Words next to each other. Chinese and Japanese have no spaces, and Windows takes every character for a word.
fn say<'a>(words: impl Iterator<Item = &'a str>) -> String {
    let dense = |c: Option<char>| c.is_some_and(|c| matches!(c as u32, 0x3000..=0x30ff | 0x31f0..=0x31ff | 0x3400..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xff9f | 0x20000..=0x3ffff));
    let mut out = String::new();
    for w in words.map(str::trim).filter(|w| !w.is_empty()) {
        if !out.is_empty() && !(dense(out.chars().last()) && dense(w.chars().next())) {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

impl Written {
    pub fn len(&self) -> usize {
        self.lines.iter().map(|l| l.words.len()).sum()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn text(&self) -> String {
        self.lines.iter().map(Line::text).collect::<Vec<_>>().join("\r\n")
    }
    /// Every line with the number of its first word.
    fn numbered(&self) -> impl Iterator<Item = (usize, &Line)> {
        self.lines.iter().scan(0, |n, l| {
            let first = *n;
            *n += l.words.len();
            Some((first, l))
        })
    }
    /// The word at a point, with a little room around it.
    pub fn word_at(&self, x: f32, y: f32) -> Option<usize> {
        let n = self.nearest(x, y)?;
        let at = self.numbered().find_map(|(first, l)| l.words.get(n.checked_sub(first)?))?.at;
        let room = at.h * 0.3;
        at.inset(-room, -room).contains(x, y).then_some(n)
    }
    /// The word that is meant by a point beside them. The line counts more than how far along it that is, so the end of a short one
    /// can be reached from anywhere behind it.
    pub fn nearest(&self, x: f32, y: f32) -> Option<usize> {
        let off = |from: f32, to: f32, v: f32| (from - v).max(v - to).max(0.0);
        let far = |r: Rect| off(r.x, r.right(), x) + 8.0 * off(r.y, r.bottom(), y);
        let all = self.numbered().flat_map(|(first, l)| l.words.iter().enumerate().map(move |(i, w)| (first + i, far(w.at))));
        all.min_by(|a, b| a.1.total_cmp(&b.1)).map(|a| a.0)
    }
    /// The first and the last word of the line that one is in.
    pub fn line_of(&self, word: usize) -> (usize, usize) {
        self.numbered().find(|(first, l)| (*first..first + l.words.len()).contains(&word)).map_or((word, word), |(first, l)| (first, first + l.words.len() - 1))
    }
    /// The words from one to another, whichever comes first, as they would be written down.
    pub fn part(&self, (a, b): (usize, usize)) -> String {
        let (a, b) = (a.min(b), a.max(b));
        let lines = self.numbered().filter_map(|(first, l)| Some(say(Self::within(first, l, a, b)?.iter().map(|w| w.text.as_str()))));
        lines.collect::<Vec<_>>().join("\r\n")
    }
    /// What to mark for them: one piece for each line, unless something else stands in between.
    pub fn marks(&self, (a, b): (usize, usize)) -> Vec<Rect> {
        let (a, b) = (a.min(b), a.max(b));
        let mut out = vec![];
        for (first, l) in self.numbered() {
            let Some(chosen) = Self::within(first, l, a, b) else { continue };
            let all = around(chosen.iter().map(|w| w.at));
            // Arabic and English in one line go opposite ways, so what is read together may stand apart.
            let others = l.words.len() > chosen.len() && l.words.iter().enumerate().any(|(i, w)| !(a..=b).contains(&(first + i)) && (all.x..all.right()).contains(&w.at.cx()));
            // Neither is a line on a photo always level.
            let tall = chosen.iter().map(|w| w.at.h).fold(0.0, f32::max);
            if others || all.h > tall * 1.7 {
                out.extend(chosen.iter().map(|w| w.at));
            } else {
                out.push(all);
            }
        }
        out
    }
    fn within(first: usize, l: &Line, a: usize, b: usize) -> Option<&[Word]> {
        let (from, to) = (a.max(first), (b + 1).min(first + l.words.len()));
        (from < to).then(|| &l.words[from - first..to - first])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rect;

    /// Every letter is ten wide and twenty high, and a line is thirty.
    fn page(lines: &[&str]) -> Written {
        let line = |(n, l): (usize, &&str)| {
            let mut x = 0.0;
            let words = l.split(' ').map(|w| {
                let at = rect(x, n as f32 * 30.0, w.chars().count() as f32 * 10.0, 20.0);
                x = at.right() + 10.0;
                Word { text: w.into(), at }
            });
            Line { words: words.collect() }
        };
        Written { w: 400.0, h: 300.0, lines: lines.iter().enumerate().map(line).collect() }
    }
    #[test]
    fn a_part_reads_like_the_whole() {
        let p = page(&["The boat leaves", "at 8:30", "from the pier"]);
        assert_eq!((p.len(), p.text().as_str()), (8, "The boat leaves\r\nat 8:30\r\nfrom the pier"));
        assert_eq!(p.part((0, 7)), p.text());
        assert_eq!(p.part((1, 1)), "boat");
        // It does not matter which way somebody drags.
        assert_eq!((p.part((2, 5)), p.part((5, 2))), ("leaves\r\nat 8:30\r\nfrom".into(), "leaves\r\nat 8:30\r\nfrom".into()));
        assert_eq!([p.line_of(0), p.line_of(4), p.line_of(6)], [(0, 2), (3, 4), (5, 7)]);
        assert_eq!((p.part((90, 95)).as_str(), Written::default().text().as_str()), ("", ""), "nothing there, nothing fails");
    }
    #[test]
    fn a_point_beside_the_words_means_the_nearest_of_its_line() {
        let p = page(&["The boat leaves", "at 8:30", "from the pier"]);
        assert_eq!((p.word_at(45.0, 10.0), p.word_at(300.0, 40.0)), (Some(1), None));
        // Far behind a short line is its end, not the longer one above it.
        assert_eq!(p.nearest(140.0, 40.0), Some(4));
        assert_eq!((p.nearest(-50.0, 62.0), p.nearest(900.0, 900.0), p.nearest(-9.0, -9.0)), (Some(5), Some(7), Some(0)));
        assert_eq!((Written::default().nearest(1.0, 1.0), Written::default().word_at(1.0, 1.0)), (None, None));
    }
    #[test]
    fn every_line_is_marked_in_one_piece() {
        let p = page(&["The boat leaves", "at 8:30"]);
        assert_eq!(p.marks((4, 1)), [rect(40.0, 0.0, 110.0, 20.0), rect(0.0, 30.0, 70.0, 20.0)]);
        assert_eq!(p.marks((0, 0)), [rect(0.0, 0.0, 30.0, 20.0)]);
        // Read from the right, with English in between: the first two do not stand next to each other.
        let word = |text: &str, x: f32| Word { text: text.into(), at: rect(x, 0.0, 30.0, 20.0) };
        let mixed = Written { w: 200.0, h: 20.0, lines: vec![Line { words: vec![word("افتح", 120.0), word("Visual", 40.0), word("Studio", 80.0), word("الآن", 0.0)] }] };
        assert_eq!(mixed.marks((0, 1)), [rect(120.0, 0.0, 30.0, 20.0), rect(40.0, 0.0, 30.0, 20.0)]);
        assert_eq!(mixed.marks((0, 2)), [rect(40.0, 0.0, 110.0, 20.0)]);
        let mut slanting = p.clone();
        slanting.lines[0].words[2].at.y = 40.0;
        assert_eq!((slanting.marks((0, 1)).len(), slanting.marks((0, 2)).len()), (1, 3));
    }
    #[test]
    fn only_languages_without_spaces_lose_them() {
        let said = |l: &str| say(l.split(' '));
        assert_eq!(said("船 は 八 時 に 出 ま す 。 Pier 2 から"), "船は八時に出ます。 Pier 2 から");
        assert_eq!(said(" The boat 8 : 30 "), "The boat 8 : 30");
        assert_eq!(said("배는 여덟 시에"), "배는 여덟 시에");
        assert_eq!(page(&["船 は 八 時"]).part((1, 2)), "は八");
    }
}
