//! A text with its looks: letters of all kinds, links, tables and pictures, as it was copied from somewhere or written here. What
//! is changed is changed in the page itself, so whatever this program knows nothing about stays as it was.
use crate::color::Color;
use crate::markup::{blocks, decls, of_tag, passed_on, tag, Id, Tree, What, NOWHERE};
use crate::parcel::{as_text, of_text};
use crate::wear::{as_style, points, sides, Place, Styles};
pub use crate::wear::{plain_sides, Edge, Look, Side};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Stands for a picture in the text.
pub const PICTURE: char = '\u{fffc}';
/// All pictures in one text take no more than that.
const ROOM: usize = 8 << 20;
/// Nor are there more of them.
const PICTURES: usize = 1000;
/// Those that are kept with it have such an address.
const OURS: &str = "kept:";

#[derive(Clone, Debug)]
pub struct Rich {
    tree: Tree,
    pictures: Vec<Arc<Vec<u8>>>,
}
/// Why there are no looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Not {
    /// There is nothing in it.
    Blank,
    /// Nobody keeps that much.
    TooMuch,
}
/// What can be done to letters.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Bold(bool),
    Italic(bool),
    Under(bool),
    Strike(bool),
    Size(f32),
    Family(String),
    Colour(Color),
}
/// Where a sign of the text comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Is {
    /// A letter, and where it is in its text.
    Letter(Id, usize),
    Break(Id),
    Picture(Id),
    /// Something else begins: a paragraph, or a cell.
    Line,
    Cell,
    /// In front of a point in a list.
    Mark(Id),
}
impl Is {
    /// What it is a part of.
    fn id(self) -> Option<Id> {
        match self {
            Is::Letter(id, _) | Is::Break(id) | Is::Picture(id) => Some(id),
            Is::Line | Is::Cell | Is::Mark(_) => None,
        }
    }
}
/// Where a picture is, which one, and how wide and high it is said to be.
pub type Placed = (usize, Option<usize>, Option<f32>, Option<f32>);
/// What there is to see.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub text: String,
    /// The looks, each with the signs it is for.
    pub looks: Vec<(usize, usize, Look)>,
    /// Its pictures: which sign it is, which picture, and how large it is to be.
    pub pictures: Vec<Placed>,
    is: Vec<Is>,
    /// Lines and cells with nothing in them, and what holds them open.
    empty: Vec<(usize, Id)>,
    /// What is said about the lines that begin there.
    places: Vec<(usize, Place)>,
    /// Where one may write if nothing is seen at all.
    blank: Option<Id>,
}
impl Seen {
    pub fn look(&self, at: usize) -> Option<&Look> {
        let n = self.looks.partition_point(|l| l.1 <= at);
        self.looks.get(n).filter(|l| l.0 <= at).map(|l| &l.2)
    }
    /// On which side each line begins. `rtl`: if nothing in the text says it.
    pub fn sides(&self, rtl: bool) -> Vec<Side> {
        sides(&self.text, &self.places, rtl)
    }
    fn begins(&self, at: usize) -> bool {
        at == 0 || matches!(self.is[at - 1], Is::Break(_) | Is::Line | Is::Cell | Is::Mark(_))
    }
    /// Nothing is written in front of the sign of a list, but behind it.
    fn past_marks(&self, at: usize) -> usize {
        let at = at.min(self.is.len());
        at + self.is[at..].iter().take_while(|i| matches!(i, Is::Mark(_))).count()
    }
}

/// How a list counts.
#[derive(Clone, Copy, PartialEq)]
enum Points {
    Sign(char),
    Number,
    Letter(bool),
    Roman(bool),
    None,
}
impl Points {
    fn said(t: &Tree, id: Id) -> Option<Points> {
        let style = t.attr(id, "style").filter(|s| s.contains("list-style")).map(decls).unwrap_or_default();
        let from_style = style.iter().rev().filter(|d| d.0 == "list-style" || d.0 == "list-style-type").find_map(|d| d.1.split(' ').find_map(|w| Points::named(&w.to_ascii_lowercase())));
        from_style.or_else(|| match t.attr(id, "type")? {
            "a" => Some(Points::Letter(false)),
            "A" => Some(Points::Letter(true)),
            "i" => Some(Points::Roman(false)),
            "I" => Some(Points::Roman(true)),
            "1" => Some(Points::Number),
            w => Points::named(&w.to_ascii_lowercase()),
        })
    }
    fn named(w: &str) -> Option<Points> {
        Some(match w {
            "disc" => Points::Sign('•'),
            "circle" => Points::Sign('◦'),
            "square" => Points::Sign('▪'),
            "decimal" => Points::Number,
            "lower-alpha" | "lower-latin" => Points::Letter(false),
            "upper-alpha" | "upper-latin" => Points::Letter(true),
            "lower-roman" => Points::Roman(false),
            "upper-roman" => Points::Roman(true),
            "none" => Points::None,
            _ => return None,
        })
    }
    fn write(self, n: i64) -> String {
        let case = |s: String, large: bool| if large { s.to_uppercase() } else { s };
        match self {
            Points::None => String::new(),
            Points::Sign(c) => format!("{c} "),
            Points::Letter(large) if n > 0 => {
                let (mut left, mut s) = (n, String::new());
                while left > 0 {
                    s.insert(0, (b'a' + ((left - 1) % 26) as u8) as char);
                    left = (left - 1) / 26;
                }
                case(s, large) + ". "
            }
            Points::Roman(large) if (1..4000).contains(&n) => {
                let (mut left, mut s) = (n, String::new());
                for (v, w) in [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
                    while left >= v {
                        s.push_str(w);
                        left -= v;
                    }
                }
                case(s, large) + ". "
            }
            _ => format!("{n}. "),
        }
    }
}

struct Walk<'a> {
    t: &'a Tree,
    styles: Styles<'a>,
    out: Seen,
    n: usize,
    /// A line ends, as soon as there is another one.
    gap: bool,
    /// There is something in this line.
    has: bool,
    mark: Option<(Id, String)>,
    /// The lists it is in: how they count, and what comes next.
    lists: Vec<(Points, i64)>,
    place: Place,
    /// What it is in, and at which place there.
    path: Vec<(Id, usize)>,
}
impl<'a> Walk<'a> {
    fn of(t: &'a Tree) -> Seen {
        let mut w = Walk { t, styles: Styles::default(), out: Seen::default(), n: 0, gap: false, has: false, mark: None, lists: vec![], place: Place::default(), path: vec![] };
        w.walk(0, &Look::default());
        w.out
    }
    fn sign(&mut self, c: char, is: Is, look: &Look) {
        self.out.text.push(c);
        self.out.is.push(is);
        self.looks(1, look);
    }
    /// That many more signs look like that.
    fn looks(&mut self, more: usize, look: &Look) {
        self.n += more;
        match self.out.looks.last_mut().filter(|l| l.2 == *look) {
            Some(l) => l.1 = self.n,
            None => self.out.looks.push((self.n - more, self.n, look.clone())),
        }
    }
    /// Something comes in this line.
    fn come(&mut self, look: &Look, place: Place) {
        if std::mem::take(&mut self.gap) {
            self.sign('\n', Is::Line, look);
        }
        if !self.has && self.out.places.last().is_none_or(|p| p.0 < self.n) && !matches!(self.out.is.last(), Some(Is::Cell)) {
            self.out.places.push((self.n, place));
        }
        if let Some((li, m)) = self.mark.take() {
            m.chars().for_each(|c| self.sign(c, Is::Mark(li), look));
        }
        self.has = true;
    }
    fn edge(&mut self) {
        self.gap |= std::mem::take(&mut self.has);
    }
    /// Whether nothing comes after a break before its paragraph ends. Such a break is not seen.
    fn ends(&self) -> bool {
        // `None`: nothing at all, `Some(true)`: another paragraph.
        fn first(t: &Tree, id: Id) -> Option<bool> {
            match &t.nodes[id].what {
                What::Text(s) => (!s.is_empty()).then_some(false),
                What::Tag { name, .. } if matches!(name.as_str(), "br" | "img") => Some(false),
                What::Tag { name, .. } if blocks(name) => Some(true),
                _ => t.nodes[id].kids.iter().find_map(|k| first(t, *k)),
            }
        }
        for (up, at) in self.path.iter().rev() {
            if let Some(end) = self.t.nodes[*up].kids[at + 1..].iter().find_map(|k| first(self.t, *k)) {
                return end;
            }
            if self.t.is_block(*up) {
                return true;
            }
        }
        true
    }
    fn walk(&mut self, id: Id, look: &Look) {
        let t = self.t;
        let (name, kids) = match &t.nodes[id].what {
            What::Text(s) => {
                if s.is_empty() {
                    self.out.blank = Some(id);
                    return;
                }
                self.come(look, self.place);
                let from = self.out.is.len();
                self.out.is.extend(s.char_indices().map(|(at, _)| Is::Letter(id, at)));
                self.out.text.extend(s.chars().map(|c| if c == '\u{a0}' { ' ' } else { c }));
                return self.looks(self.out.is.len() - from, look);
            }
            What::Tag { name, .. } => (name.as_str(), &t.nodes[id].kids),
        };
        match name {
            "br" => {
                let (ends, had) = (self.ends(), self.has);
                if !ends || !had {
                    self.come(look, self.place);
                }
                if !ends {
                    self.sign('\n', Is::Break(id), look);
                    self.has = false;
                } else if !had {
                    self.out.empty.push((self.n, id));
                }
                return;
            }
            "img" => {
                self.come(look, self.place);
                self.sign(PICTURE, Is::Picture(id), look);
                let style = t.style(id);
                let side = |k: &str| {
                    let s = style.iter().find(|d| d.0 == k).and_then(|d| points(&d.1)).map(|p| p * 4.0 / 3.0);
                    s.or_else(|| t.attr(id, k)?.trim_end_matches("px").parse().ok()).filter(|n| (0.0..=20_000.0).contains(n))
                };
                self.out.pictures.push((self.n - 1, ours(t, id), side("width"), side("height")));
                return;
            }
            _ => {}
        }
        let (own, place) = if id == 0 { (look.clone(), self.place) } else { self.styles.worn(t, id, look, self.place) };
        let around = std::mem::replace(&mut self.place, place);
        let block = blocks(name);
        if kids.is_empty() && !matches!(name, "hr" | "col") {
            self.out.blank = Some(id);
        }
        if block {
            self.edge();
        }
        match name {
            "ol" => self.lists.push((Points::said(t, id).unwrap_or(Points::Number), t.attr(id, "start").and_then(|s| s.trim().parse().ok()).unwrap_or(1))),
            "ul" => self.lists.push((Points::said(t, id).unwrap_or(Points::Sign('•')), 1)),
            "li" => {
                let (kind, next) = self.lists.last().copied().unwrap_or((Points::Sign('•'), 1));
                let n = t.attr(id, "value").and_then(|s| s.trim().parse().ok()).unwrap_or(next);
                if let Some(l) = self.lists.last_mut() {
                    l.1 = n.saturating_add(1);
                }
                self.mark = Some((id, Points::said(t, id).unwrap_or(kind).write(n))).filter(|m| !m.1.is_empty());
            }
            _ => {}
        }
        // Cells stand beside each other, also those with nothing in them.
        let row = name == "tr" && kids.iter().filter(|k| matches!(t.name(**k), "td" | "th")).count() > 1;
        let mut first = true;
        if row {
            self.come(&own, place.row());
        }
        for (n, k) in kids.iter().enumerate() {
            self.path.push((id, n));
            if row && matches!(t.name(*k), "td" | "th") {
                (self.gap, self.has) = (false, false);
                if !std::mem::take(&mut first) {
                    self.sign('\t', Is::Cell, &own);
                }
                let (from, open) = (self.n, self.out.empty.len());
                self.walk(*k, &own);
                if self.n == from && self.out.empty.len() == open {
                    self.out.empty.push((self.n, *k));
                }
            } else {
                self.walk(*k, &own);
            }
            self.path.pop();
        }
        match name {
            "li" => self.mark = None,
            "ol" | "ul" => drop(self.lists.pop()),
            "tr" if row => (self.gap, self.has) = (false, true),
            _ => {}
        }
        if block {
            self.edge();
        }
        self.place = around;
    }
}
/// Which of the pictures that are kept with it that is.
fn ours(t: &Tree, id: Id) -> Option<usize> {
    t.attr(id, "src")?.strip_prefix(OURS)?.parse().ok()
}
/// A picture that stands for a smiley says so.
fn smiley(t: &Tree, id: Id) -> Option<&str> {
    t.attr(id, "alt").map(str::trim).filter(|a| !a.is_empty() && a.chars().count() <= 12 && !a.is_ascii() && !a.chars().any(char::is_alphanumeric))
}

#[derive(Serialize, Deserialize)]
struct Packed {
    html: String,
    #[serde(default)]
    pictures: Vec<String>,
}

/// The kind of picture, by how its file begins. Other files are none.
fn kind(b: &[u8]) -> Option<&'static str> {
    let head = |from: usize, s: &[u8]| b.get(from..).is_some_and(|b| b.starts_with(s));
    let first = b.iter().position(|c| !c.is_ascii_whitespace() && !matches!(c, 0xef | 0xbb | 0xbf)).unwrap_or(0);
    Some(match () {
        _ if head(0, b"\x89PNG") => "png",
        _ if head(0, b"\xff\xd8\xff") => "jpeg",
        _ if head(0, b"GIF8") => "gif",
        _ if head(0, b"BM") => "bmp",
        _ if head(0, b"RIFF") && head(8, b"WEBP") => "webp",
        _ if head(4, b"ftypavif") || head(4, b"ftypavis") => "avif",
        _ if head(0, b"II*\0") || head(0, b"MM\0*") => "tiff",
        _ if head(0, b"\0\0\x01\0") => "x-icon",
        _ if head(first, b"<") && b[first..b.len().min(4000)].windows(4).any(|w| w == b"<svg") => "svg+xml",
        _ => return None,
    })
}
/// What is in an address that holds a picture itself.
fn data(src: &str) -> Option<Vec<u8>> {
    let (head, body) = src.get(5..).filter(|_| src.get(..5).is_some_and(|d| d.eq_ignore_ascii_case("data:")))?.split_once(',')?;
    let head = head.to_ascii_lowercase();
    if !head.trim_start().starts_with("image/") {
        return None;
    }
    let mut out = vec![];
    let (body, mut at) = (body.as_bytes(), 0);
    while at < body.len() {
        let hex = (body[at] == b'%').then(|| u8::from_str_radix(std::str::from_utf8(body.get(at + 1..at + 3)?).ok()?, 16).ok()).flatten();
        out.push(hex.unwrap_or(body[at]));
        at += if hex.is_some() { 3 } else { 1 };
    }
    if head.split(';').any(|p| p.trim() == "base64") {
        return of_text(std::str::from_utf8(&out).ok()?);
    }
    Some(out)
}

fn decl(k: &str, v: String) -> (String, String) {
    (k.into(), v)
}
/// Where something new is written.
#[derive(Clone, Copy, Debug)]
enum Spot {
    Text(Id, usize),
    Before(Id),
    After(Id),
    /// At the end of what is in there.
    In(Id),
}

impl PartialEq for Rich {
    fn eq(&self, o: &Rich) -> bool {
        self.pictures == o.pictures && self.tree.html() == o.tree.html()
    }
}
impl Rich {
    /// What another program has copied. `file`: what is in a picture it refers to, if that may be read. `None`: there is nothing in
    /// it, or too much.
    pub fn read(html: &str, file: impl Fn(&str) -> Option<Vec<u8>>) -> Option<Rich> {
        Rich::take(html, file).ok()
    }
    pub fn take(html: &str, file: impl Fn(&str) -> Option<Vec<u8>>) -> Result<Rich, Not> {
        let mut r = Rich { tree: Tree::read(html).ok_or(Not::TooMuch)?, pictures: vec![] };
        r.collect(ROOM, |src| if src.get(..5).is_some_and(|d| d.eq_ignore_ascii_case("data:")) { data(src) } else { file(src) });
        if r.seen().is.is_empty() {
            return Err(Not::Blank);
        }
        Ok(r)
    }
    /// Nobody sees anything in it.
    pub fn blank(&self) -> bool {
        self.text().trim().is_empty()
    }
    /// Take in the pictures. The ones from the internet stay there.
    fn collect(&mut self, mut room: usize, get: impl Fn(&str) -> Option<Vec<u8>>) {
        let mut n = 0;
        let mut had: HashMap<String, usize> = HashMap::new();
        for id in self.tree.all() {
            if self.tree.name(id) != "img" {
                continue;
            }
            let src = self.tree.attr(id, "src").unwrap_or("").to_string();
            let low: String = src.chars().take(8).collect::<String>().to_ascii_lowercase();
            n += 1;
            if (low.starts_with("http:") || low.starts_with("https:")) && n <= PICTURES {
                continue;
            }
            let found = had.get(&src).copied().or_else(|| {
                let b = Arc::new(get(&src).filter(|b| kind(b).is_some())?);
                if !self.pictures.contains(&b) {
                    room = room.checked_sub(b.len())?;
                }
                Some(self.keep(b))
            });
            match found.filter(|_| n <= PICTURES) {
                Some(n) => {
                    self.tree.set_attr(id, "src", format!("{OURS}{n}"));
                    had.insert(src, n);
                }
                None => {
                    if let Some(s) = smiley(&self.tree, id).map(String::from) {
                        let t = self.tree.new_node(What::Text(s));
                        self.tree.before(t, id);
                    }
                    self.tree.cut(id)
                }
            }
        }
    }
    fn keep(&mut self, b: Arc<Vec<u8>>) -> usize {
        self.pictures.iter().position(|p| Arc::ptr_eq(p, &b) || *p == b).unwrap_or_else(|| {
            self.pictures.push(b);
            self.pictures.len() - 1
        })
    }
    /// A text that has no looks yet. It gets those a mail usually has, because without any other programs choose strange ones.
    pub fn plain(text: &str) -> Rich {
        let mut r = Rich { tree: Tree::default(), pictures: vec![] };
        let n = r.tree.new_node(tag(if text.contains('\n') { "div" } else { "span" }));
        r.tree.set_attr(n, "style", "font-family:Calibri,Arial,sans-serif;font-size:11pt".into());
        r.tree.last(n, 0);
        let hold = r.tree.new_node(What::Text(String::new()));
        r.tree.last(hold, n);
        r.write(hold, 0, text);
        r
    }
    pub fn picture(&self, n: usize) -> Option<&Arc<Vec<u8>>> {
        self.pictures.get(n)
    }
    pub fn pictures(&self) -> usize {
        self.pictures.len()
    }
    pub fn seen(&self) -> Seen {
        Walk::of(&self.tree)
    }
    pub fn text(&self) -> String {
        self.seen().text
    }
    /// The letters alone, for programs that know nothing else. A line with nothing but pictures in it is none there.
    pub fn letters(&self) -> String {
        self.lettered().0
    }
    /// And where each of them is in the text, with the end of it at last.
    fn lettered(&self) -> (String, Vec<usize>) {
        let s = self.seen();
        let (mut out, mut places, mut at) = (String::new(), vec![], 0);
        let mut had = false;
        for l in s.text.split('\n') {
            let (mut line, mut from, mut left) = (String::new(), vec![], false);
            for c in l.chars() {
                match s.is[at] {
                    Is::Picture(id) => match smiley(&self.tree, id) {
                        Some(a) => {
                            line.push_str(a);
                            from.extend(a.chars().map(|_| at));
                        }
                        None => left = true,
                    },
                    _ => {
                        line.push(c);
                        from.push(at);
                    }
                }
                at += 1;
            }
            if !(left && line.trim().is_empty()) {
                if had {
                    out.push('\n');
                    places.push(from.first().copied().unwrap_or(at).saturating_sub(1));
                }
                out.push_str(&line);
                places.extend(from);
                had = true;
            }
            at += 1;
        }
        places.push(at - 1);
        (out, places)
    }
    /// Somebody went on writing while only the letters were there: do the same here. Gives back where the caret is then. `None`: these
    /// are not its letters.
    pub fn catch_up(&mut self, was: &str, now: &str, caret: usize) -> Option<usize> {
        let (letters, places) = self.lettered();
        if letters.trim_end() != was.trim_end() {
            return None;
        }
        if now != was {
            let (old, new): (Vec<char>, Vec<char>) = (was.chars().collect(), now.chars().collect());
            let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
            let tail = old.iter().rev().zip(new.iter().rev()).take(old.len().min(new.len()) - head).take_while(|(a, b)| a == b).count();
            let place = |n: usize| places[n.min(places.len() - 1)];
            let from = place(head);
            let to = if old.len() - tail > head { place(old.len() - tail - 1) + 1 } else { from };
            self.replace(from, to, &new[head..new.len() - tail].iter().collect::<String>());
        }
        let now = self.lettered().1;
        Some(now[caret.min(now.len() - 1)])
    }
    /// What goes to the clipboard, with everything in it.
    pub fn html(&self) -> String {
        self.tree.html_with(&|src| {
            let p = self.pictures.get(src.strip_prefix(OURS)?.parse::<usize>().ok()?)?;
            Some(format!("data:image/{};base64,{}", kind(p).unwrap_or("png"), as_text(p)))
        })
    }
    /// As it is kept.
    pub fn pack(&self) -> String {
        let used: HashSet<usize> = self.tree.all().into_iter().filter_map(|i| ours(&self.tree, i)).collect();
        let pictures = self.pictures.iter().enumerate().map(|(n, p)| if used.contains(&n) { as_text(p) } else { String::new() }).collect();
        serde_json::to_string(&Packed { html: self.tree.html(), pictures }).unwrap_or_default()
    }
    pub fn unpack(s: &str) -> Option<Rich> {
        let p: Packed = serde_json::from_str(s).ok()?;
        let mut r = Rich { tree: Tree::again(&p.html)?, pictures: vec![] };
        r.collect(usize::MAX, |src| of_text(p.pictures.get(src.strip_prefix(OURS)?.parse::<usize>().ok()?)?));
        Some(r)
    }

    // Writing in it.

    fn block(&self, id: Id) -> Id {
        self.tree.ups(id).find(|u| self.tree.is_block(*u)).unwrap_or(0)
    }
    fn cell(&self, id: Id) -> Id {
        self.tree.ups(id).find(|u| matches!(self.tree.name(*u), "td" | "th")).unwrap_or(0)
    }
    fn link(&self, id: Id) -> Option<Id> {
        self.tree.ups(id).find(|u| self.tree.name(*u) == "a")
    }
    /// The part of `up` that `id` is in.
    fn top(&self, id: Id, up: Id) -> Id {
        std::iter::once(id).chain(self.tree.ups(id)).find(|i| self.tree.nodes[*i].up == up).unwrap_or(id)
    }
    /// Cut a text in two. Gives back the second part.
    fn split(&mut self, id: Id, at: usize) -> Id {
        let rest = self.tree.text_mut(id).map(|t| t.split_off(at)).unwrap_or_default();
        let n = self.tree.new_node(What::Text(rest));
        self.tree.after(n, id);
        n
    }
    /// What can be written: no signs that only steer something, and none that stands for a picture.
    fn clean(text: &str) -> String {
        text.replace("\r\n", "\n").chars().map(|c| if c == '\r' { '\n' } else { c }).filter(|c| *c != PICTURE && (matches!(c, '\n' | '\t') || !c.is_control())).collect()
    }
    /// Write in the text `id`. New lines are breaks in the same paragraph.
    fn write(&mut self, id: Id, at: usize, text: &str) {
        let text = Rich::clean(text);
        if !text.contains('\n') {
            return self.tree.text_mut(id).unwrap().insert_str(at, &text);
        }
        self.split(id, at);
        let (mut all, mut br) = (vec![], id);
        for (n, l) in text.split('\n').enumerate() {
            if n > 0 {
                br = self.tree.new_node(tag("br"));
                all.push(br);
            }
            all.push(self.tree.new_node(What::Text(l.into())));
        }
        let (up, at, on) = (self.tree.nodes[id].up, self.tree.index(id) + 1, *all.last().unwrap());
        self.tree.put(all, up, at);
        // The last break of a paragraph is not seen, unless there is one more.
        if text.ends_with('\n') && !self.seen().is.contains(&Is::Break(br)) {
            let more = self.tree.new_node(tag("br"));
            self.tree.after(more, on);
        }
    }
    /// Where a letter goes that is written there.
    fn spot(&self, s: &Seen, at: usize) -> Spot {
        let at = s.past_marks(at);
        if let Some(e) = s.empty.iter().find(|e| e.0 == at) {
            let br = self.tree.name(e.1) == "br";
            return if br { Spot::Before(e.1) } else { Spot::In(self.deep(e.1)) };
        }
        if !s.begins(at) {
            let Some(id) = s.is[at - 1].id() else { unreachable!("a line begins there") };
            // After a link one writes something else, unless it goes on.
            let next = s.is[at..].iter().find_map(|i| i.id()).and_then(|n| self.link(n));
            if let Some(a) = self.link(id).filter(|a| next != Some(*a)) {
                return Spot::After(a);
            }
            return match s.is[at - 1] {
                Is::Letter(id, n) => Spot::Text(id, n + self.width(id, n)),
                _ => Spot::After(id),
            };
        }
        match s.is[at..].iter().find(|i| i.id().is_some()) {
            Some(Is::Letter(id, n)) => Spot::Text(*id, *n),
            Some(Is::Picture(id) | Is::Break(id)) => Spot::Before(*id),
            _ => match s.blank.filter(|_| s.is.is_empty()) {
                Some(id) if self.tree.text(id).is_some() => Spot::Text(id, 0),
                Some(id) => Spot::In(id),
                None => Spot::In(0),
            },
        }
    }
    /// The innermost thing in there that has nothing in it.
    fn deep(&self, id: Id) -> Id {
        let mut at = id;
        while let Some(k) = self.tree.nodes[at].kids.iter().find(|k| self.tree.text(**k).is_none() && !matches!(self.tree.name(**k), "hr" | "col")) {
            at = *k;
        }
        at
    }
    /// How many bytes the letter there takes.
    fn width(&self, id: Id, at: usize) -> usize {
        self.tree.text(id).and_then(|t| t[at..].chars().next()).map_or(0, char::len_utf8)
    }
    /// A text to write in, for the caret at that place.
    fn hold(&mut self, s: &Seen, at: usize) -> (Id, usize) {
        let spot = self.spot(s, at);
        if let Spot::Text(id, n) = spot {
            return (id, n);
        }
        let n = self.tree.new_node(What::Text(String::new()));
        match spot {
            Spot::Before(id) => self.tree.before(n, id),
            Spot::After(id) => self.tree.after(n, id),
            Spot::In(id) | Spot::Text(id, _) => self.tree.last(n, id),
        }
        (n, 0)
    }
    fn remove(&mut self, a: usize, b: usize) {
        let s = self.seen();
        // A break nobody sees would be seen once what is before it is gone.
        let seen: HashSet<Id> = s.is.iter().filter_map(|i| if let Is::Break(id) = i { Some(*id) } else { None }).chain(s.empty.iter().map(|e| e.1)).collect();
        for id in self.tree.all() {
            if self.tree.name(id) == "br" && !seen.contains(&id) {
                self.tree.cut(id);
            }
        }
        let len = s.is.len();
        let (a, mut b) = (a.min(len), b.min(len));
        if a >= b {
            return;
        }
        if let (Is::Mark(li), true) = (s.is[a], s.is[a..b].iter().all(|i| matches!(i, Is::Mark(_)))) {
            // It is no point any more, but an ordinary line in the same place.
            return self.tree.rename(li, "div");
        }
        if a == 0 && b == len {
            // What is written next looks like what was there.
            let look = s.looks.iter().find(|l| !matches!(s.is[l.0], Is::Mark(_))).or(s.looks.first()).map(|l| l.2.clone()).unwrap_or_default();
            self.tree.take(0, 0, self.tree.nodes[0].kids.len());
            let (n, t) = (self.tree.new_node(tag("span")), self.tree.new_node(What::Text(String::new())));
            self.tree.set_style(n, &as_style(&Look { link: false, under: look.under && !look.link, colour: look.colour.filter(|_| !look.link), ..look }));
            self.tree.last(t, n);
            return self.tree.last(n, 0);
        }
        let across = s.is[a..b].iter().any(|i| matches!(i, Is::Line | Is::Cell));
        while across && b < len && matches!(s.is[b], Is::Mark(_)) {
            b += 1;
        }
        let head = !s.begins(a);
        let breaks = matches!(s.is.get(b), Some(Is::Break(_)));
        let tail = matches!(s.is.get(b), Some(Is::Letter(..) | Is::Picture(_)));
        let mut hold = None;
        if !head && !tail && !breaks {
            // An empty line stays, and something has to hold it open.
            hold = [a, b].iter().find_map(|n| s.empty.iter().find(|e| e.0 == *n && self.tree.name(e.1) == "br")).map(|e| e.1);
            let first = s.is[a..b].iter().find_map(|i| match i {
                Is::Letter(id, _) | Is::Break(id) | Is::Picture(id) => Some(*id),
                _ => None,
            });
            if let (None, Some(first)) = (hold, first) {
                let br = self.tree.new_node(tag("br"));
                self.tree.before(br, first);
                hold = Some(br);
            }
        }
        let (mut texts, mut gone): (Vec<(Id, usize, usize)>, Vec<Id>) = (vec![], vec![]);
        for i in &s.is[a..b] {
            match *i {
                Is::Letter(id, n) => {
                    let end = n + self.width(id, n);
                    match texts.last_mut().filter(|t| t.0 == id) {
                        Some(t) => t.2 = end,
                        None => texts.push((id, n, end)),
                    }
                }
                Is::Break(id) | Is::Picture(id) => gone.push(id),
                _ => {}
            }
        }
        if across {
            gone.extend(s.empty.iter().filter(|e| (a..=b).contains(&e.0) && Some(e.1) != hold && self.tree.name(e.1) == "br").map(|e| e.1));
        }
        for (id, from, to) in texts {
            self.tree.text_mut(id).unwrap().drain(from..to);
            if self.tree.text(id) == Some("") {
                gone.push(id);
            }
        }
        for id in gone {
            let up = self.tree.nodes[id].up;
            self.tree.cut(id);
            self.prune(up, across);
        }
        if let (true, Some(Is::Letter(h, _) | Is::Picture(h)), Some(Is::Letter(t, _) | Is::Picture(t) | Is::Break(t))) = (head && across, a.checked_sub(1).map(|n| s.is[n]), s.is.get(b).copied()) {
            self.join(h, t);
        }
        // The paragraph that is gone may have been all that kept the lines before and after it apart.
        let apart = [(a > 0 && s.is[a - 1] == Is::Line).then(|| a - 1), (head && s.is.get(b) == Some(&Is::Line)).then_some(a)];
        for at in apart.into_iter().flatten().filter(|_| across) {
            let now = self.seen();
            let first = match now.is.get(at) {
                Some(Is::Letter(id, _) | Is::Picture(id) | Is::Break(id)) => Some(*id),
                Some(_) => None,
                None => hold,
            };
            if let Some(id) = first.filter(|id| self.tree.there(*id) && now.is.len() < len - (b - a)) {
                let br = self.tree.new_node(tag("br"));
                self.tree.before(br, id);
            }
        }
    }
    /// Take away what has nothing in it any more. `rows`: those of tables too.
    fn prune(&mut self, id: Id, rows: bool) {
        let mut at = id;
        while at != 0 && at != NOWHERE && self.tree.there(at) && !self.tree.full(at) {
            let up = self.tree.nodes[at].up;
            match self.tree.name(at) {
                "td" | "th" if !rows => return,
                "td" | "th" => {}
                _ => self.tree.cut(at),
            }
            at = up;
        }
    }
    /// The line `t` begins goes on where the one with `h` in it ends.
    fn join(&mut self, h: Id, t: Id) {
        let (a, b) = (self.block(h), self.block(t));
        if a == b || self.cell(h) != self.cell(t) {
            return;
        }
        let (ha, tb) = (self.top(h, a), self.top(t, b));
        let (ha_at, tb_at) = (self.tree.index(ha), self.tree.index(tb));
        let after: Vec<Id> = self.tree.nodes[a].kids[ha_at + 1..].to_vec();
        for k in after {
            if self.tree.name(k) != "br" {
                break;
            }
            self.tree.cut(k);
        }
        let run: Vec<Id> = self.tree.nodes[b].kids[tb_at..].iter().copied().take_while(|k| !self.tree.is_block(*k)).collect();
        // What came after it in the same paragraph is still on a line of its own.
        let within = (a == 0 || self.tree.ups(t).any(|u| u == a)).then(|| self.top(t, a));
        let next = within.map(|p| self.tree.index(p) + 1);
        let rest = next.and_then(|n| self.tree.nodes[a].kids.get(n).copied()).filter(|n| !self.tree.is_block(*n));
        let mut looks = of_tag(self.tree.name(b));
        looks.extend(passed_on(&self.tree.style(b)));
        let last = run.iter().rev().copied().find(|k| self.tree.full(*k)).unwrap_or(ha);
        let mut on = ha;
        let mut hold = None;
        if !looks.is_empty() && passed_on(&self.tree.style(a)) != looks {
            let n = self.tree.new_node(tag("span"));
            self.tree.set_style(n, &looks);
            self.tree.after(n, ha);
            hold = Some(n);
        }
        for k in run {
            match hold {
                Some(n) => self.tree.last(k, n),
                None => self.tree.after(k, on),
            }
            on = k;
        }
        let mut end = last;
        while let Some(k) = self.tree.nodes[end].kids.iter().rev().find(|k| self.tree.full(**k)) {
            end = *k;
        }
        // One that nobody saw at its end does the same now.
        if rest.is_some() && self.tree.name(end) != "br" {
            let br = self.tree.new_node(tag("br"));
            self.tree.after(br, hold.unwrap_or(on));
        }
        self.prune(b, true);
    }
    /// Write something else from `a` to `b`. Gives back where that is now: what belongs to a table or a list may still be there.
    pub fn replace(&mut self, a: usize, b: usize, text: &str) -> (usize, usize) {
        let (was, old, text) = (self.seen(), self.tree.clone(), Rich::clean(text));
        let len = was.is.len();
        let (a, b) = (a.min(len), b.clamp(a.min(len), len));
        let look = self.look_at(&was, a);
        self.remove(a, b);
        let mut now = self.seen();
        // The sign of a point that has become empty is gone, and everything after it is further ahead.
        let own = |s: &Seen, to: usize| s.is.iter().take(to).filter(|i| i.id().is_some()).count();
        let from = if own(&now, a) == own(&was, a) { a } else { now.is.len().saturating_sub(len - b) };
        let mut at = now.past_marks(from);
        if !text.is_empty() {
            if now.is.is_empty() && text.contains('\n') {
                // One line is a piece of something, several are a paragraph.
                let only = self.tree.nodes[0].kids.first().copied().filter(|k| self.tree.name(*k) == "span");
                only.into_iter().for_each(|k| self.tree.rename(k, "div"));
            }
            let (on, n) = self.hold(&now, at);
            self.write(on, n, &text);
            now = self.seen();
        }
        if !self.right(&was, &now, (a, b), &text) {
            self.flat(old, &was, (a, b), &text, &look);
            at = a;
        }
        (at, at + text.chars().count())
    }
    /// Whether everything else is still there, and looks as it did.
    fn right(&self, was: &Seen, now: &Seen, (a, b): (usize, usize), text: &str) -> bool {
        fn letters(s: &Seen, from: usize, to: usize) -> impl Iterator<Item = (char, Option<&Look>)> {
            let all = s.text.chars().zip(&s.is).enumerate().filter(move |(n, (c, i))| (from..to).contains(n) && i.id().is_some() && !c.is_whitespace());
            let mut run = 0;
            all.map(move |(n, (c, _))| {
                while s.looks.get(run).is_some_and(|l| l.1 <= n) {
                    run += 1;
                }
                (c, s.looks.get(run).map(|l| &l.2))
            })
        }
        let (built, len) = (was.is.iter().any(|i| matches!(i, Is::Mark(_) | Is::Cell)), was.is.len());
        if !built {
            let want = was.text.chars().take(a).chain(text.chars()).chain(was.text.chars().skip(b));
            if !now.text.chars().eq(want) {
                return false;
            }
        }
        let new = text.chars().filter(|c| !c.is_whitespace()).map(|c| (c, None));
        let want = letters(was, 0, a).chain(new).chain(letters(was, b, len));
        let mut now = letters(now, 0, usize::MAX);
        want.into_iter().all(|(c, l)| now.next().is_some_and(|n| n.0 == c && (built || l.is_none() || n.1 == l))) && now.next().is_none()
    }
    /// Put all of it together anew, a paragraph for each line: whatever was strange about the page, no letter is lost and each looks
    /// as it did.
    fn flat(&mut self, old: Tree, s: &Seen, (a, b): (usize, usize), text: &str, look: &Look) {
        self.tree = old;
        let mut t = Tree::default();
        let mut line = t.new_node(tag("div"));
        t.last(line, 0);
        let end = |t: &mut Tree, line: Id| {
            if !t.full(line) {
                let br = t.new_node(tag("br"));
                t.last(br, line);
            }
        };
        let signs: Vec<(char, Is)> = s.text.chars().zip(s.is.iter().copied()).collect();
        type Run = (String, Look, Option<Id>, Option<Id>);
        let (mut runs, mut on): (Vec<Run>, usize) = (vec![], 0);
        let mut add = |c: char, look: &Look, link: Option<Id>, picture: Option<Id>| match runs
            .last_mut()
            .filter(|r| c != '\n' && !r.0.ends_with('\n') && r.1 == *look && r.2 == link && r.3.is_none() && picture.is_none())
        {
            Some(r) => r.0.push(c),
            None => runs.push((c.into(), look.clone(), link, picture)),
        };
        for (n, c) in signs.iter().enumerate().map(|(n, c)| (n, Some(c))).chain([(signs.len(), None)]) {
            if n == a {
                text.chars().for_each(|c| add(c, look, None, None));
            }
            let Some((c, is)) = c.filter(|_| !(a..b).contains(&n)) else { continue };
            while s.looks[on].1 <= n {
                on += 1;
            }
            let look = &s.looks[on].2;
            add(*c, look, is.id().filter(|_| look.link).and_then(|i| self.link(i)), if let Is::Picture(i) = is { Some(*i) } else { None });
        }
        for (text, look, link, picture) in runs {
            if text == "\n" {
                end(&mut t, line);
                line = t.new_node(tag("div"));
                t.last(line, 0);
                continue;
            }
            let mut up = line;
            if let Some(a) = link {
                up = t.new_node(What::Tag { name: "a".into(), attrs: vec![("href".into(), self.tree.attr(a, "href").unwrap_or("").into())] });
                if !look.under {
                    t.set_attr(up, "style", "text-decoration:none".into());
                }
                t.last(up, line);
            }
            let own = t.new_node(tag("span"));
            let mut style = as_style(&look);
            style.extend(look.colour.filter(|_| look.link).map(|c| ("color".into(), c.hex())));
            t.set_style(own, &style);
            t.last(own, up);
            let new = t.new_node(picture.map_or(What::Text(text), |p| self.tree.nodes[p].what.clone()));
            t.last(new, own);
        }
        end(&mut t, line);
        self.tree = t;
    }
    /// The text was changed to `new`, with the caret where that happened. Gives back what was written into it, and where the caret
    /// is now: what belongs to a table or a list may still be there.
    pub fn follow(&mut self, new: &str, caret: usize) -> ((usize, usize), usize) {
        let (old, new): (Vec<char>, Vec<char>) = (self.text().chars().collect(), new.chars().collect());
        let after = new.len() - caret.min(new.len());
        let tail = old.iter().rev().zip(new.iter().rev()).take(after).take_while(|(a, b)| a == b).count();
        let head = old.iter().zip(&new).take(old.len().min(new.len()) - tail).take_while(|(a, b)| a == b).count();
        let to = new.len() - tail;
        let now = if old == new { (head, to) } else { self.replace(head, old.len() - tail, &new[head..to].iter().collect::<String>()) };
        (now, now.1.saturating_sub(to - caret.clamp(head, to)))
    }
    /// A part of it by itself.
    pub fn part(&self, a: usize, b: usize) -> Rich {
        let mut r = self.clone();
        let s = self.seen();
        let cells = |s: &Seen, back: bool| {
            let cell = |i: &&Is| matches!(i, Is::Cell);
            if back {
                s.is.iter().rev().take_while(cell).count()
            } else {
                s.is.iter().take_while(cell).count()
            }
        };
        let own = Seen { is: s.is[a.min(s.is.len())..b.min(s.is.len())].to_vec(), ..Default::default() };
        r.remove(b, usize::MAX);
        r.remove(0, a);
        // The cells before and after it are still there, with nothing in them.
        for back in [false, true] {
            loop {
                let now = r.seen();
                let at = if back { now.is.len() } else { 0 };
                let Some(e) = now.empty.iter().find(|e| e.0 == at).filter(|_| cells(&now, back) > cells(&own, back)) else { break };
                let cell = if r.tree.name(e.1) == "br" { r.cell(e.1) } else { e.1 };
                if cell == 0 {
                    break;
                }
                r.tree.cut(cell);
            }
        }
        r
    }
    /// Put another one into it. Gives back where that ends.
    pub fn put(&mut self, at: usize, other: &Rich) -> usize {
        let s = self.seen();
        if s.is.is_empty() && s.empty.is_empty() {
            *self = other.clone();
            return self.text().chars().count();
        }
        let left = s.is.len() - at.min(s.is.len());
        let mut tree = other.tree.clone();
        for id in tree.all() {
            if let Some(b) = tree.attr(id, "src").and_then(|s| other.pictures.get(s.strip_prefix(OURS)?.parse::<usize>().ok()?)) {
                let n = self.keep(b.clone());
                tree.set_attr(id, "src", format!("{OURS}{n}"));
            }
        }
        let (text, n) = self.hold(&s, at);
        self.split(text, n);
        let mut on = text;
        if tree.nodes[0].kids.iter().any(|k| tree.is_block(*k)) {
            // Paragraphs go between two halves of the one that was there.
            loop {
                let up = self.tree.nodes[on].up;
                if up == 0 || self.tree.is_block(up) && !matches!(self.tree.name(up), "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
                    break;
                }
                let at = self.tree.index(on) + 1;
                let rest = self.tree.take(up, at, self.tree.nodes[up].kids.len());
                let half = self.tree.new_node(self.tree.nodes[up].what.clone());
                self.tree.after(half, up);
                self.tree.put(rest, half, 0);
                on = up;
            }
        }
        let first = on;
        for k in tree.nodes[0].kids.clone() {
            let k = self.tree.graft(&tree, k);
            self.tree.after(k, on);
            on = k;
        }
        let at = self.tree.index(on) + 1;
        for e in [Some(first), self.tree.nodes[self.tree.nodes[on].up].kids.get(at).copied()].into_iter().flatten() {
            self.prune(e, false);
        }
        let now = self.seen();
        let end = now.is.len().saturating_sub(left);
        // At the end of the last line of it, and not where the next one begins.
        end - usize::from(end > 0 && left > 0 && now.is[end - 1] == Is::Line && s.is.get(at.wrapping_sub(1)) != Some(&Is::Line))
    }

    // Changing how it looks.

    /// The texts in a part of it, cut out so that nothing else is in them.
    fn texts(&mut self, a: usize, b: usize) -> Vec<Id> {
        let s = self.seen();
        let mut all: Vec<(Id, usize, usize)> = vec![];
        for i in &s.is[a.min(s.is.len())..b.min(s.is.len())] {
            if let Is::Letter(id, n) = *i {
                let end = n + self.width(id, n);
                match all.last_mut().filter(|t| t.0 == id) {
                    Some(t) => t.2 = end,
                    None => all.push((id, n, end)),
                }
            }
        }
        all.into_iter()
            .map(|(id, from, to)| {
                if to < self.tree.text(id).map_or(0, str::len) {
                    self.split(id, to);
                }
                if from > 0 {
                    self.split(id, from)
                } else {
                    id
                }
            })
            .collect()
    }
    /// Cut `up` in pieces so that nothing but `id` is in the one it is in.
    fn alone(&mut self, id: Id, up: Id) {
        let mut on = id;
        while on != up {
            let p = self.tree.nodes[on].up;
            let at = self.tree.index(on);
            for (from, to, before) in [(at + 1, self.tree.nodes[p].kids.len(), false), (0, at, true)] {
                if from == to {
                    continue;
                }
                let n = self.tree.new_node(self.tree.nodes[p].what.clone());
                let part = self.tree.take(p, from, to);
                self.tree.put(part, n, 0);
                if before {
                    self.tree.before(n, p);
                } else {
                    self.tree.after(n, p);
                }
            }
            on = p;
        }
    }
    /// Something around a text that has nothing else in it, to say how it looks.
    fn own(&mut self, id: Id) -> Id {
        let up = self.tree.nodes[id].up;
        if self.tree.name(up) == "span" && self.tree.nodes[up].kids.len() == 1 {
            return up;
        }
        let n = self.tree.new_node(tag("span"));
        self.tree.before(n, id);
        self.tree.last(id, n);
        n
    }
    pub fn change(&mut self, a: usize, b: usize, c: &Change) {
        for id in self.texts(a, b) {
            let line = match c {
                Change::Under(on) => Some(("underline", *on)),
                Change::Strike(on) => Some(("line-through", *on)),
                _ => None,
            };
            if let Some((line, on)) = line {
                self.unline(id, line);
                if on {
                    let own = self.own(id);
                    let mut all = self.tree.style(own);
                    let was = all.iter().rposition(|d| matches!(d.0.as_str(), "text-decoration" | "text-decoration-line")).map(|n| all.remove(n).1).filter(|v| v != "none");
                    all.retain(|d| !matches!(d.0.as_str(), "text-decoration" | "text-decoration-line"));
                    all.push(decl("text-decoration", was.map_or(line.into(), |w| format!("{w} {line}"))));
                    self.tree.set_style(own, &all);
                }
                continue;
            }
            let says = match c {
                Change::Bold(on) => decl("font-weight", if *on { "bold" } else { "normal" }.into()),
                Change::Italic(on) => decl("font-style", if *on { "italic" } else { "normal" }.into()),
                Change::Size(n) => decl("font-size", format!("{}pt", (n * 10.0).round() / 10.0)),
                Change::Family(f) => decl("font-family", f.clone()),
                Change::Colour(c) => decl("color", c.hex()),
                Change::Under(_) | Change::Strike(_) => continue,
            };
            let own = self.own(id);
            let mut all = self.tree.style(own);
            all.retain(|d| d.0 != says.0);
            all.push(says);
            self.tree.set_style(own, &all);
        }
        self.tidy();
    }
    /// A line under or through something is drawn by whatever it is in, so it has to come out of that.
    fn unline(&mut self, id: Id, line: &str) {
        let ups: Vec<Id> = self.tree.ups(id).take_while(|u| !self.tree.is_block(*u)).collect();
        for u in ups {
            let name = self.tree.name(u).to_string();
            let style = self.tree.style(u);
            let said = |d: &&(String, String)| matches!(d.0.as_str(), "text-decoration" | "text-decoration-line");
            let says = style.iter().rev().find(said).map(|d| d.1.to_ascii_lowercase());
            let tag_has = of_tag(&name).iter().any(|d| d.1 == line) || line == "underline" && (name == "ins" || name == "a");
            if !(says.as_ref().is_some_and(|s| s.contains(line)) || says.is_none() && tag_has) {
                continue;
            }
            self.alone(id, u);
            let rest = says.unwrap_or_default().split_whitespace().filter(|w| *w != line && *w != "none").collect::<Vec<_>>().join(" ");
            let mut all: Vec<_> = style.into_iter().filter(|d| !said(&d)).collect();
            if !rest.is_empty() {
                all.push(decl("text-decoration", rest));
            } else if name == "a" {
                all.push(decl("text-decoration", "none".into()));
            }
            if tag_has && name != "a" {
                self.tree.rename(u, "span");
            }
            self.tree.set_style(u, &all);
        }
    }
    /// Take all looks away that a part of it has for itself. Links stay links.
    pub fn undress(&mut self, a: usize, b: usize) {
        for id in self.texts(a, b) {
            let ups: Vec<Id> = self.tree.ups(id).take_while(|u| !self.tree.is_block(*u)).collect();
            if let Some(top) = ups.last() {
                self.alone(id, *top);
            }
            for u in ups {
                if self.tree.name(u) == "a" {
                    self.tree.set_attr(u, "style", String::new());
                } else {
                    self.tree.unwrap(u);
                }
            }
            let up = self.block(id);
            if up == 0 {
                // Without any a mail program would choose strange ones.
                let own = self.own(id);
                self.tree.set_attr(own, "style", "font-family:Calibri,Arial,sans-serif;font-size:11pt".into());
            }
        }
        self.tidy();
    }
    /// Put pieces together again that say the same.
    fn tidy(&mut self) {
        for id in self.tree.all() {
            if !self.tree.there(id) || self.tree.text(id).is_some() {
                continue;
            }
            let mut n = 0;
            while n + 1 < self.tree.nodes[id].kids.len() {
                let (a, b) = (self.tree.nodes[id].kids[n], self.tree.nodes[id].kids[n + 1]);
                if let (Some(_), Some(t)) = (self.tree.text(a), self.tree.text(b)) {
                    let t = t.to_string();
                    self.tree.text_mut(a).unwrap().push_str(&t);
                    self.tree.cut(b);
                } else if matches!(self.tree.name(a), "span" | "a") && self.tree.nodes[a].what == self.tree.nodes[b].what {
                    let kids = self.tree.take(b, 0, self.tree.nodes[b].kids.len());
                    let at = self.tree.nodes[a].kids.len();
                    self.tree.put(kids, a, at);
                    self.tree.cut(b);
                } else {
                    n += 1;
                }
            }
        }
    }
    /// How a letter written there would look.
    pub fn at(&self, caret: usize) -> Look {
        self.look_at(&self.seen(), caret)
    }
    fn look_at(&self, s: &Seen, at: usize) -> Look {
        let (id, itself) = match self.spot(s, at) {
            Spot::Text(id, _) | Spot::Before(id) | Spot::After(id) => (id, false),
            Spot::In(id) => (id, id != 0),
        };
        let mut all: Vec<Id> = itself.then_some(id).into_iter().chain(self.tree.ups(id)).collect();
        all.reverse();
        let mut styles = Styles::default();
        all.into_iter().fold(Look::default(), |l, i| styles.worn(&self.tree, i, &l, Place::default()).0)
    }
    /// How the letters from `a` to `b` look: what is true of all of them, and the rest as in the first one.
    pub fn of(&self, a: usize, b: usize) -> Look {
        let s = self.seen();
        let mut all = s.looks.iter().filter(|l| l.0 < b && l.1 > a && s.is[l.0.max(a)..l.1.min(b)].iter().any(|i| matches!(i, Is::Letter(..)))).map(|l| &l.2);
        let mut out = all.next().cloned().unwrap_or_else(|| self.at(a));
        for l in all {
            out.bold &= l.bold;
            out.italic &= l.italic;
            out.under &= l.under;
            out.strike &= l.strike;
        }
        out
    }
}
/// For what is new: how it looks once these changes are made.
pub fn changed(mut l: Look, all: &[Change]) -> Look {
    for c in all {
        match c {
            Change::Bold(on) => l.bold = *on,
            Change::Italic(on) => l.italic = *on,
            Change::Under(on) => l.under = *on,
            Change::Strike(on) => l.strike = *on,
            Change::Size(n) => l.size = *n,
            Change::Family(f) => l.family.clone_from(f),
            Change::Colour(c) => l.colour = Some(*c),
        }
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::rgb;
    /// As Outlook puts a signature on the clipboard.
    const SIGNATURE: &str = "<html xmlns:o=\"urn:x\"><head><style><!-- p.MsoNormal {margin:0in; font-size:11.0pt; font-family:\"Aptos\",sans-serif;} --></style></head><body lang=EN-US><!--StartFragment-->\n\
<p class=MsoNormal>Best\nregards,<o:p></o:p></p>\n<p class=MsoNormal><o:p>&nbsp;</o:p></p>\n\
<table class=MsoNormalTable border=0 cellpadding=0><tr><td style='padding:0in'><p class=MsoNormal><![if !vml]><img width=60 height=40 src=\"file:///C:/T/image001.png\" v:shapes=\"P\"><![endif]></p></td>\n\
<td style='padding:0in 0in 0in 8.0pt'><p class=MsoNormal><b><span style='font-size:14.0pt;color:#2F5BD0'>Nora\n Lind</span></b></p>\n\
<p class=MsoNormal><i>Harbour office</i> | <a href=\"mailto:nora@example.com\">nora@example.com</a></p></td></tr></table><!--EndFragment--></body></html>";
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nand so on";
    fn signature() -> Rich {
        Rich::read(SIGNATURE, |p| (p == "file:///C:/T/image001.png").then(|| PNG.to_vec())).unwrap()
    }
    fn of(html: &str) -> Rich {
        Rich::read(html, |_| None).unwrap()
    }
    fn find(r: &Rich, what: &str) -> (usize, usize) {
        let t = r.text();
        let at = t[..t.find(what).unwrap()].chars().count();
        (at, at + what.chars().count())
    }

    #[test]
    fn a_signature_is_read_with_all_of_it() {
        let r = signature();
        assert_eq!(r.text(), "Best regards,\n \n\u{fffc}\tNora Lind\nHarbour office | nora@example.com");
        assert_eq!(r.letters(), "Best regards,\n \n\tNora Lind\nHarbour office | nora@example.com");
        let name = r.of(find(&r, "Nora").0, find(&r, "Lind").1);
        assert_eq!((name.bold, name.size, name.colour, name.family.as_str()), (true, 14.0, Some(rgb(0x2f5bd0)), "Aptos,sans-serif"));
        assert!(r.of(find(&r, "Harbour").0, find(&r, "office").1).italic);
        let link = r.of(find(&r, "nora@").0, find(&r, ".com").1);
        assert!(link.link && link.under && !link.italic && link.size == 11.0);
        assert_eq!(r.seen().pictures, [(16, Some(0), Some(60.0), Some(40.0))]);
        // What goes out has the picture in it, and nothing of the other program.
        let html = r.html();
        assert!(html.contains("<table") && html.contains("src=\"data:image/png;base64,iVBORw0KGgph") && html.contains("mailto:nora@example.com"), "{html}");
        for not in ["Mso", "o:p", "v:shapes", "file:", "kept:"] {
            assert!(!html.contains(not), "{not}: {html}");
        }
        let back = Rich::unpack(&r.pack()).unwrap();
        assert!(back == r && back.html() == html);
        assert_eq!(Rich::read(&html, |_| None).unwrap().html(), html, "and what is pasted here again is the same");
    }
    /// What is seen was written down by hand.
    #[test]
    fn it_reads_as_it_was_seen() {
        for (html, want) in [
            (
                "<table><tr><td>Item</td><td>Q1</td><td>Q2</td></tr><tr><td>Bolts</td><td></td><td>12.50</td></tr><tr><td></td><td>7</td><td></td></tr></table>after",
                "Item\tQ1\tQ2\nBolts\t\t12.50\n\t7\t\nafter",
            ),
            ("a<table><tr><td><p>b</p><p>c</p></td><td><p>d</p></td></tr><tr><td>e</td></tr></table>f", "a\nb\nc\td\ne\nf"),
            ("<table><tr><td><br></td><td><p></p></td></tr></table>", "\t"),
            ("<ol type=a start=3><li>x<li>y</ol><ol><li value=7>z<li>w</ol>", "c. x\nd. y\n7. z\n8. w"),
            ("<ol type=I start=3><li>x<li>y</ol><ul type=square><li>z</ul><ul style='list-style:none'><li>w</ul>", "III. x\nIV. y\n▪ z\nw"),
            ("<ol><li>a<ol style='list-style-type:lower-alpha'><li>b<li>c</ol><li>d</ol>", "1. a\na. b\nb. c\n2. d"),
            ("<pre>all:\n\tcc x.c</pre>", "all:\n\tcc x.c"),
            ("<p>a</p>\n\n<p></p><p>b</p><p><br></p><p>c</p>", "a\nb\n\nc"),
            ("Hi <img alt='😀' src='file:///x.png'> <img alt='Logo' src='file:///y.png'>.", "Hi 😀 ."),
        ] {
            assert_eq!(of(html).text(), want, "{html}");
            assert_eq!(Rich::unpack(&of(html).pack()).unwrap().text(), want, "{html}");
        }
        assert_eq!((Points::Letter(false).write(703), Points::Roman(false).write(1994), Points::Roman(true).write(0)), ("aaa. ".into(), "mcmxciv. ".into(), "0. ".into()));
        // One from the internet that stands for a smiley says so where there are only letters.
        assert_eq!(of("<p>Hi <img alt='😀' src='https://a.b/c.png'></p><p><img src='https://a.b/c.png'></p><p>x</p>").letters(), "Hi 😀\nx");
        assert_eq!((Rich::take("<p> </p>", |_| None).err(), Rich::take(&"<b>x</b>".repeat(130_000), |_| None).err()), (Some(Not::Blank), Some(Not::TooMuch)));
    }
    /// Three thousand rows, as a program for tables copies them.
    #[test]
    fn a_large_table_keeps_its_looks() {
        let row = |i: usize| format!("<tr height=20 style='height:15.0pt'>{}</tr>", (0..10).map(|j| format!("<td class=xl65 align=right>{}</td>", i * j)).collect::<String>());
        let head = "<html><head><style><!-- .xl65 {color:black; font-size:11.0pt; font-family:Calibri;} td {padding:0px;} --></style></head><body><table>";
        let html = format!("{head}{}</table></body></html>", (0..3000).map(row).collect::<String>());
        let r = Rich::take(&html, |_| None).map_err(|_| ()).unwrap();
        let back = Rich::unpack(&r.pack()).unwrap();
        assert_eq!(back.text().lines().count(), 3000);
        assert!(back.text().ends_with("26991"));
    }
    #[test]
    fn nothing_typed_is_lost_on_the_way() {
        let through = |r: &Rich| Rich::read(&crate::markup::from_clip(&crate::markup::to_clip(&r.html())).unwrap(), |_| None).unwrap();
        // A word is cut with the space after it, and put in somewhere else.
        let mut r = Rich::plain("one two three");
        let part = r.part(4, 8);
        r.replace(4, 8, "");
        assert_eq!((part.letters().as_str(), r.put(0, &through(&part))), ("two ", 4));
        assert_eq!(r.text(), "two one three");
        assert_eq!(through(&Rich::plain("one two").part(3, 4)).text(), " ");
        for t in ["Regards, \nNora", "a  b", " lead", "x\n\n\ny", "a\n", "end ", "tab\tx\t", "\t", " "] {
            let r = Rich::plain(t);
            assert_eq!((r.text().as_str(), r.letters().as_str()), (t, t));
            assert_eq!((Rich::unpack(&r.pack()).unwrap().text().as_str(), through(&r).text().as_str()), (t, t));
        }
        // A picture alone.
        let s = signature();
        let (a, b) = find(&s, "\u{fffc}");
        let p = s.part(a, b);
        assert_eq!((p.letters().as_str(), through(&p).pictures()), ("", 1));
    }
    #[test]
    fn what_was_written_before_the_looks_were_there_is_in_them() {
        let was = signature().letters();
        let at = was[..was.find("Lind").unwrap()].chars().count();
        let now = was.replace("Lind", "Berg, MSc");
        let mut r = signature();
        let caret = r.catch_up(&was, &now, at + 9).unwrap();
        assert_eq!((r.letters(), r.pictures()), (now, 1));
        let (a, b) = find(&r, "Berg, MSc");
        assert!(caret == b && r.of(a, b).bold);
        let mut r = of("<p>a</p><p><img src='https://a.b/c'></p><p>b</p>");
        assert_eq!((r.letters().as_str(), r.catch_up("a\nb", "a\nb!", 4)), ("a\nb", Some(6)));
        assert_eq!((r.text().as_str(), r.catch_up("x", "y", 0)), ("a\n\u{fffc}\nb!", None));
    }
    #[test]
    fn what_is_typed_goes_where_it_was_typed() {
        // `<`: backspace.
        fn keys(html: &str, at: usize, what: &str) -> (String, usize, Rich) {
            use crate::edit::{Move, TextBox};
            let mut r = of(html);
            let mut t = TextBox::many(&r.text());
            t.place(at, false);
            for c in what.chars() {
                match c {
                    '<' => t.delete(Move::Left),
                    c => t.insert(&c.to_string()),
                }
                let caret = r.follow(&t.text, t.caret).1;
                if r.text() != t.text {
                    t = TextBox::many(&r.text());
                }
                t.place(caret, false);
            }
            (t.text, t.caret, r)
        }
        for (html, at, what, want, caret) in [
            ("<ul><li>one</li><li>two</li></ul>", 6, "abc", "• one\n• abctwo", 11),
            ("<ul><li>one</li><li>two</li></ul>", 7, "abc", "• one\n• abctwo", 11),
            ("<ol><li>one</li><li>two</li></ol>", 1, "abc", "1. abcone\n2. two", 6),
            ("<ul><li>one</li><li>two</li></ul>", 5, "\nnew", "• one\nnew\n• two", 9),
            ("y<p>b<br>c</p>tail", 2, "<", "yb\nc\ntail", 1),
            ("<div dir=ltr>y<div>b<br>c</div>tail</div>", 2, "<", "yb\nc\ntail", 1),
            ("<table><tr><td>a</td><td></td><td>c</td></tr></table>", 2, "xy", "a\txy\tc", 4),
            ("<table><tr><td><p>a</p></td><td><p><b></b></p></td></tr></table>", 2, "x", "a\tx", 3),
            ("<p>a</p><p><br></p>", 2, "x<\tz", "a\n\tz", 4),
        ] {
            let (t, c, r) = keys(html, at, what);
            assert_eq!((t.as_str(), c), (want, caret), "{html} {}", r.html());
        }
        for html in ["<a href='https://a.b'>one<br>two</a>", "<a href='https://a.b'><p>one</p><p>two</p></a>"] {
            let (t, _, r) = keys(html, 3, "xy");
            assert!(t == "onexy\ntwo" && r.of(3, 5).link, "{}", r.html());
            assert!(!keys(html, 7, "xy").2.of(7, 9).link);
        }
        // Everything is written over, at once or through an input method that empties it first.
        let mut r = of("<span style='font-family:Georgia;font-size:20pt;color:red'>hello</span>");
        r.follow("", 0);
        r.follow("明", 1);
        assert_eq!((r.at(1).size, r.at(1).family.as_str(), r.at(0).colour), (20.0, "Georgia", Some(rgb(0xff0000))));
    }
    #[test]
    fn a_letter_looks_as_was_said_before() {
        for html in [SIGNATURE, "<p>a <a href='https://a.b'><b>c</b></a> d</p><ul><li><i>e</i></li><li><br></li></ul><table><tr><td></td><td style='color:red'></td></tr></table>f<br><br><u>g</u>"] {
            let r = Rich::read(html, |_| Some(PNG.to_vec())).unwrap();
            let s = r.seen();
            for at in 0..=s.is.len() {
                let (said, mut now) = (r.at(at), r.clone());
                let (a, b) = now.replace(at, at, "x");
                assert_eq!(b, a + 1);
                assert_eq!(now.seen().look(a), Some(&said), "at {at} in {:?}", s.text);
            }
        }
    }
    #[test]
    fn looks_of_all_kinds_are_known() {
        let look = |html: &str| of(html).of(0, 1);
        let l = look("<span style='font:700 14px/20px \"Segoe UI\",sans-serif'>x</span>");
        assert_eq!((l.bold, l.italic, l.size, l.family.as_str()), (true, false, 10.5, "Segoe UI,sans-serif"));
        let l = look("<span style='font:12px \"Arial Rounded MT Bold\"'>x</span>");
        assert_eq!((l.bold, l.family.as_str()), (false, "Arial Rounded MT Bold"));
        let l = look("<font face='Comic Sans MS' size='+2' color=ff0000>x</font>");
        assert_eq!((l.size, l.colour), (18.0, Some(rgb(0xff0000))));
        let back = |s: &str| look(&format!("<span style='{s}'>x</span>")).back.map(Color::hex);
        assert_eq!(back("background-color:rgba(0,0,0,0.05)").as_deref(), Some("#f2f2f2"), "a light shade and no black");
        assert_eq!((back("background:transparent"), back("background-color:rgba(0,0,0,0)")), (None, None));
        assert_eq!(look("<div style='background:#1e1e1e'><span style='background:rgba(255,255,255,.1)'>x</span></div>").back.map(Color::hex).as_deref(), Some("#353535"));
        assert_eq!(of("a<img src='https://a.b/c.png' width=5 height=inf>").seen().pictures, [(1, None, Some(5.0), None)]);
        assert_eq!(of("<p style='font-size:infpt'>a</p>").at(0).size, 12.0);
    }
    #[test]
    fn lines_begin_where_it_is_said_or_as_they_run() {
        let of = |html: &str| of(html).seen().sides(true).iter().map(|s| (s.from, s.to, s.rtl, s.edge)).collect::<Vec<_>>();
        assert_eq!(of("<p>one</p><p>two</p>"), [(0, 7, false, Edge::Left)]);
        assert_eq!(of("<p>אחת</p><p align=center>two<br>three</p><p style='text-align:end'>x</p>"), [(0, 4, true, Edge::Right), (4, 14, false, Edge::Centre), (14, 15, false, Edge::Right)]);
        assert_eq!(of("<div dir=rtl><p>one</p><p dir=ltr>12</p><p dir=auto>two</p></div>"), [(0, 4, true, Edge::Right), (4, 10, false, Edge::Left)]);
        assert_eq!(of("<div dir=rtl>one<table align=right><tr><td align=center>a</td><td>b</td></tr></table></div>"), [(0, 7, true, Edge::Right)]);
        assert_eq!(of("<div dir=rtl><ul><li>one</ul></div>x"), [(0, 6, true, Edge::Right), (6, 7, false, Edge::Left)]);
    }
    #[test]
    fn pictures_of_every_kind_go_on() {
        for (head, kind) in [("iVBORw0KGgo=", "png"), ("UklGRgAAAABXRUJQ", "webp"), ("PHN2ZyB4bWxucz0iIj48L3N2Zz4=", "svg+xml")] {
            let html = format!("a<img src=\"data:image/{kind};base64,{head}\">");
            assert_eq!(of(&html).html(), html);
        }
        assert!(of("a<img src='DATA:image/svg+xml;utf8,%3Csvg xmlns=\"x\"/>'>").html().contains("src=\"data:image/svg+xml;base64,PHN2ZyB4bWxucz0ieCIvPg==\""));
        assert_eq!(of("a<img src='data:image/png;base64,PGh0bWw+'><img src='data:image/png;base64,!!'><img src='data:image/png'>").text(), "a");
        // Words that look like the place of a picture are words.
        let r = Rich::read("<p>src=\"kept:0\" <img src=x></p>", |_| Some(PNG.to_vec())).unwrap();
        assert!(r.html().starts_with("<p>src=\"kept:0\" <img src=\"data:"), "{}", r.html());
        // The same one twice takes its room once, and what was kept once is always had again.
        let big = |n: u8| [PNG, &vec![n; 5 << 20]].concat();
        let two = |a: u8, b: u8| Rich::read("<p>x<img src=a><img src=b></p>", |s| Some(big(if s == "a" { a } else { b }))).unwrap();
        assert_eq!((two(1, 1).seen().pictures.len(), two(1, 2).seen().pictures.len()), (2, 1));
        let mut r = two(1, 1);
        r.put(1, &two(2, 2));
        assert_eq!(Rich::unpack(&r.pack()).unwrap().seen().pictures.len(), 4);
    }
    #[test]
    fn a_picture_that_cannot_be_had_is_left_out() {
        let r = of("a<img src='file:///C:/secret.png'><img src='data:text/html;base64,AAAA'><img src='https://a.b/c.png' width=5>b");
        assert_eq!((r.text().as_str(), r.pictures()), ("a\u{fffc}b", 0));
        assert!(Rich::read("<p> </p><img src=x>", |_| None).is_none());
    }
    #[test]
    fn writing_keeps_the_looks_around_it() {
        let mut r = signature();
        let (a, b) = find(&r, "Lind");
        r.replace(a, b, "Berg");
        let (a, b) = find(&r, "Berg");
        assert!(r.of(a, b).bold && r.of(a, b).size == 14.0);
        let (a, _) = find(&r, "Best");
        r.replace(a, a, "The very ");
        // Another line in the same cell, and one goes.
        let (_, b) = find(&r, "Berg");
        r.replace(b, b, "\nHarbour master");
        assert_eq!(r.text(), "The very Best regards,\n \n\u{fffc}\tNora Berg\nHarbour master\nHarbour office | nora@example.com");
        let (a, b) = find(&r, "\nHarbour master");
        r.replace(a, b, "");
        // The picture. What was beside it stays there.
        let (a, b) = find(&r, "\u{fffc}");
        r.replace(a, b, "");
        assert_eq!(r.text(), "The very Best regards,\n \n\tNora Berg\nHarbour office | nora@example.com");
        assert!(r.html().contains("<table") && !r.pack().contains("iVBOR"));
        // After a link one goes on without it.
        let n = r.text().chars().count();
        r.replace(n, n, " or call");
        assert!(!r.of(n + 1, n + 3).link && r.html().contains("nora@example.com</a> or call"), "{}", r.html());
        // Everything is written over in the letters of its beginning.
        let n = r.text().chars().count();
        r.replace(0, n, "x");
        assert_eq!((r.text().as_str(), r.at(1).size, r.at(1).family.as_str()), ("x", 11.0, "Aptos,sans-serif"));
    }
    #[test]
    fn lines_come_together_and_apart() {
        let mut r = of("<p style='color:red'>one</p><p style='color:blue'><b>two</b> x</p><div>three</div>");
        r.replace(3, 4, "");
        assert_eq!(r.text(), "onetwo x\nthree");
        assert_eq!((r.at(2).colour, r.at(5).colour, r.at(5).bold), (Some(rgb(0xff0000)), Some(rgb(0xff)), true));
        // A cell does not run into the next one.
        let mut r = of("<table><tr><td>a</td><td>b</td></tr><tr><td>c</td><td>d</td></tr></table>");
        assert_eq!(r.text(), "a\tb\nc\td");
        r.replace(1, 2, "");
        assert_eq!(r.text(), "a\tb\nc\td");
        r.replace(2, 5, "");
        assert_eq!(r.text(), "a\t\n\td", "two empty cells to write in");
        r.replace(2, 2, "x");
        assert_eq!(r.text(), "a\tx\n\td");
        r.replace(4, 4, "y");
        assert_eq!(r.text(), "a\tx\ny\td");
        // Points in a list, and one that is none any more.
        let mut r = of("<ul><li>a</li><li>b</li></ul><ol start=4><li>c</li></ol>");
        assert_eq!(r.text(), "• a\n• b\n4. c");
        r.replace(3, 6, "");
        assert_eq!(r.text(), "• ab\n4. c");
        let mut r = of("<ul><li>a</li><li>b</li></ul>");
        r.replace(5, 6, "");
        assert_eq!(r.text(), "• a\nb");
    }
    #[test]
    fn letters_are_dressed_and_undressed() {
        let mut r = Rich::plain("one two three");
        r.change(4, 7, &Change::Bold(true));
        r.change(4, 7, &Change::Under(true));
        r.change(4, 7, &Change::Strike(true));
        r.change(0, 13, &Change::Size(18.0));
        let l = r.of(4, 7);
        assert!(l.bold && l.under && l.strike && l.size == 18.0 && l.family.starts_with("Calibri"));
        assert!(!r.of(0, 13).bold && r.of(0, 13).size == 18.0);
        r.change(5, 6, &Change::Under(false));
        assert!(!r.of(5, 6).under && r.of(5, 6).strike && r.of(4, 5).under && r.of(6, 7).under);
        r.change(4, 7, &Change::Bold(false));
        assert!(!r.of(4, 7).bold);
        r.change(0, 3, &Change::Family("Georgia".into()));
        r.change(0, 3, &Change::Colour(rgb(0xc00000)));
        assert_eq!((r.of(0, 3).family.as_str(), r.of(0, 3).colour), ("Georgia", Some(rgb(0xc00000))));
        assert_eq!(Rich::unpack(&r.pack()).unwrap().seen().looks, r.seen().looks);
        // Out of what something else is in: a tag, a link, half of it.
        let mut r = of("<p><u>one <b>two</b> three</u> <a href='https://a.b'>four</a></p>");
        r.change(4, 7, &Change::Under(false));
        assert_eq!(r.text(), "one two three four");
        assert!(r.of(0, 3).under && !r.of(4, 7).under && r.of(4, 7).bold && r.of(8, 13).under);
        r.change(14, 18, &Change::Under(false));
        assert!(r.of(14, 18).link && !r.of(14, 18).under);
        r.undress(4, 7);
        assert!(!r.of(4, 7).bold && r.of(0, 3).under);
        r.undress(0, 18);
        assert!(r.of(14, 18).link && !r.of(0, 13).under && r.text() == "one two three four", "{}", r.html());
    }
    #[test]
    fn a_part_of_it_and_another_one_in_it() {
        let r = signature();
        let (a, _) = find(&r, "Nora");
        let (_, b) = find(&r, "Harbour");
        let part = r.part(a + 5, b);
        assert_eq!(part.text(), "Lind\nHarbour");
        assert!(part.of(0, 4).bold && part.of(5, 9).italic);
        let mut t = of("<p>before after</p>");
        assert_eq!(t.put(7, &part), 20);
        assert_eq!(t.text(), "before \nLind\nHarbour\nafter");
        let mut t = of("<p>before after</p>");
        assert_eq!(t.put(7, &of("<b>and</b> ")), 10);
        assert_eq!(t.text(), "before andafter");
        let mut t = of("<p>one</p>");
        assert_eq!(t.put(3, &r), 3 + 1 + r.text().chars().count());
        assert!(t.pictures() == 1 && t.html().contains("data:image"));
        // Into nothing, it is all there is.
        let mut t = Rich::plain("x");
        t.replace(0, 1, "");
        t.put(0, &r);
        assert_eq!(t.html(), r.html());
    }
    #[test]
    fn what_is_typed_ends_up_where_the_caret_is() {
        let mut r = of("<b>aaa</b>aaa");
        // One more of the same letter: only the caret tells which one is new.
        assert_eq!(r.follow("aaaaaaa", 3), ((2, 3), 3));
        assert!(r.of(0, 4).bold && !r.of(4, 5).bold);
        assert_eq!(r.follow("aaaaaa", 6), ((6, 6), 6));
        assert!(r.of(0, 4).bold);
        let mut r = Rich::plain("");
        for (n, t) in ["a", "a\n", "a\n\n", "a\n\nb", "a\nb", "ab"].into_iter().enumerate() {
            let caret = [1, 2, 3, 4, 2, 1][n];
            assert_eq!(r.follow(t, caret).1, caret, "{t:?}");
            assert_eq!(r.text(), t);
        }
    }
    /// Letter by letter: what was not chosen is still there and looks as it did, also in lists, tables and pages of other programs.
    #[test]
    fn whatever_is_done_the_rest_stays_as_it_is() {
        type Seen1 = Vec<(usize, char, Look)>;
        let letters = |r: &Rich| -> Seen1 {
            let s = r.seen();
            let all = s.text.chars().enumerate().filter(|(n, c)| s.is[*n].id().is_some() && (!c.is_whitespace()));
            all.map(|(n, c)| (n, c, s.look(n).cloned().unwrap_or_default())).collect()
        };
        let same = |a: &[(usize, char, Look)], b: &[(usize, char, Look)]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a.1, &a.2) == (b.1, &b.2));
        let seeds = [
            "<ul><li>one</li><li><b>two</b> three<ol><li>in</li></ol></li></ul><p>end</p>",
            "<table><tr><td>a</td><td></td><td><p>b</p><p>c</p></td></tr><tr><td><i>d</i><br></td><td>e</td></tr></table>after",
            "<div style='color:#333'>x<blockquote>q<br><br>r</blockquote><a href='https://a.b'><p>one</p><p>two</p></a></div><pre>p\n  q</pre>",
            "<p dir=rtl>أحمد <b>زكي</b></p><p class=x style='font:bold 9pt Arial'>k <span style='font-weight:400'>l</span> <img src='https://a.b/c.png'></p>",
        ];
        let mut dice = 0x2545_f491u32;
        let mut roll = move |n: usize| {
            dice ^= dice << 13;
            dice ^= dice >> 17;
            dice ^= dice << 5;
            dice as usize % n
        };
        for round in 0..1200 {
            let mut r = of(seeds[round % seeds.len()]);
            let mut did = vec![];
            for _ in 0..4 {
                let (was, text) = (letters(&r), r.text());
                let len = text.chars().count();
                let a = roll(len + 1);
                let b = (a + [0, 0, 1, 2, 5, 40][roll(6)]).min(len);
                let (head, tail): (Seen1, Seen1) = (was.iter().filter(|l| l.0 < a).cloned().collect(), was.iter().filter(|l| l.0 >= b).cloned().collect());
                let what = roll(8);
                did.push((what, a, b));
                let new = match what {
                    0..=4 => {
                        let new = ["", "x", "\n", "u v", "s\nt", "k\t"][roll(6)];
                        let all: String = text.chars().take(a).chain(new.chars()).chain(text.chars().skip(b)).collect();
                        r.follow(&all, a + new.chars().count());
                        new.chars().filter(|c| !c.is_whitespace()).count()
                    }
                    5 => {
                        let at = r.replace(a, b, "").0;
                        r.put(at, &of("<p>P<b>Q</b></p><p>R</p>"));
                        3
                    }
                    _ => {
                        if what == 6 {
                            r.change(a, b, &Change::Italic(true));
                        } else {
                            r.undress(a, b);
                        }
                        assert_eq!(r.text(), text, "{did:?}");
                        was.len() - head.len() - tail.len()
                    }
                };
                let now = letters(&r);
                assert_eq!(now.len(), head.len() + new + tail.len(), "{did:?} {text:?} {:?}", r.text());
                let rest = now[..head.len()].iter().chain(&now[now.len() - tail.len()..]).zip(head.iter().chain(&tail));
                let other = rest.clone().find(|(x, y)| (x.1, &x.2) != (y.1, &y.2));
                assert!(other.is_none(), "{did:?} {text:?} {other:?} {}", r.tree.html());
            }
            assert!(same(&letters(&Rich::unpack(&r.pack()).unwrap()), &letters(&r)), "{did:?} {}", r.tree.html());
        }
    }
    /// Any change of the text gives the text a plain field would have, however it is put together.
    #[test]
    fn it_reads_like_a_plain_text_whatever_is_written() {
        let mut dice = 0x9e37_79b9u32;
        let mut roll = move |n: usize| {
            dice ^= dice << 13;
            dice ^= dice >> 17;
            dice ^= dice << 5;
            dice as usize % n.max(1)
        };
        let seeds = [
            "<p>one</p><p>&nbsp;</p><p><b>two</b> three</p>",
            "one<br><br>two<div>three<p>four</p>five</div><p><br></p>",
            "<div><p>a<br></p><p><br></p><p><br></p><h1>b</h1></div>c",
            "<p style='color:red'><i>a<u>b</u></i><img src='https://a.b/c.png'>c</p><div><div>d</div></div><span>e</span>",
        ];
        for round in 0..800 {
            let mut r = of(seeds[round % seeds.len()]);
            let mut want: Vec<char> = r.text().chars().collect();
            let mut did = vec![];
            for _ in 0..8 {
                let a = roll(want.len() + 1);
                let b = (a + [0, 0, 1, 1, 3, 9][roll(6)]).min(want.len());
                let new = ["", "x", "\n", "y z", "p\nq", "\n\n", "w\n"][roll(7)];
                did.push((a, b, new));
                r.replace(a, b, new);
                want.splice(a..b, new.chars());
                assert_eq!(r.text(), want.iter().collect::<String>(), "{did:?} {}", r.tree.html());
                if roll(3) == 0 && !want.is_empty() {
                    let (a, b) = (roll(want.len()), roll(want.len() + 1));
                    r.change(a.min(b), a.max(b), &[Change::Bold(roll(2) == 0), Change::Under(roll(2) == 0), Change::Size(14.0)][roll(3)]);
                    assert_eq!(r.text(), want.iter().collect::<String>(), "{did:?} {}", r.tree.html());
                }
            }
            let back = Rich::unpack(&r.pack()).unwrap();
            assert_eq!(back.text().split_whitespace().collect::<Vec<_>>(), r.text().split_whitespace().collect::<Vec<_>>());
        }
    }
}
