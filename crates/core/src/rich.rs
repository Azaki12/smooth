//! A text with its looks: letters of all kinds, links, tables and pictures, as it was copied from somewhere or written here. What
//! is changed is changed in the page itself, so whatever this program knows nothing about stays as it was.
use crate::color::{rgb, Color};
use crate::markup::{blocks, of_tag, passed_on, tag, Id, Tree, What, NOWHERE};
use crate::parcel::{as_text, of_text};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;

/// Stands for a picture in the text.
pub const PICTURE: char = '\u{fffc}';
/// All pictures in one text take no more than that.
const ROOM: usize = 8 << 20;
/// Those that are kept with it have such an address.
const OURS: &str = "kept:";

#[derive(Clone, Debug)]
pub struct Rich {
    tree: Tree,
    pictures: Vec<Arc<Vec<u8>>>,
}
/// How letters look.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub bold: bool,
    pub italic: bool,
    pub under: bool,
    pub strike: bool,
    /// In points.
    pub size: f32,
    /// Names of typefaces, the best one first. Empty: whatever the other program takes.
    pub family: String,
    pub colour: Option<Color>,
    pub back: Option<Color>,
    pub link: bool,
}
impl Default for Look {
    fn default() -> Self {
        Look { bold: false, italic: false, under: false, strike: false, size: 12.0, family: String::new(), colour: None, back: None, link: false }
    }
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
    /// Lines with nothing in them, and what holds them open.
    empty: Vec<(usize, Id)>,
}
impl Seen {
    pub fn look(&self, at: usize) -> Option<&Look> {
        self.looks.iter().find(|l| l.0 <= at && at < l.1).map(|l| &l.2)
    }
    fn begins(&self, at: usize) -> bool {
        at == 0 || matches!(self.is[at - 1], Is::Break(_) | Is::Line | Is::Cell | Is::Mark(_))
    }
}

struct Walk<'a> {
    t: &'a Tree,
    out: Seen,
    n: usize,
    gap: Option<Is>,
    /// There is something in this line.
    has: bool,
    mark: Option<(Id, String)>,
    /// Where the row of a table began.
    row: usize,
    /// What it is in, and at which place there.
    path: Vec<(Id, usize)>,
}
impl Walk<'_> {
    fn sign(&mut self, c: char, is: Is, look: &Look) {
        self.out.text.push(c);
        self.out.is.push(is);
        self.n += 1;
        match self.out.looks.last_mut().filter(|l| l.2 == *look) {
            Some(l) => l.1 = self.n,
            None => self.out.looks.push((self.n - 1, self.n, look.clone())),
        }
    }
    /// Something comes in this line.
    fn come(&mut self, look: &Look) {
        if let Some(g) = self.gap.take() {
            self.sign(if g == Is::Cell { '\t' } else { '\n' }, g, look);
        }
        if let Some((li, m)) = self.mark.take() {
            m.chars().for_each(|c| self.sign(c, Is::Mark(li), look));
        }
        self.has = true;
    }
    fn edge(&mut self) {
        if std::mem::take(&mut self.has) {
            self.gap = Some(Is::Line);
        }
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
                if !s.is_empty() {
                    self.come(look);
                }
                for (at, c) in s.char_indices() {
                    self.sign(if c == '\u{a0}' { ' ' } else { c }, Is::Letter(id, at), look);
                }
                return;
            }
            What::Tag { name, .. } => (name.as_str(), &t.nodes[id].kids),
        };
        match name {
            "br" => {
                let (ends, had) = (self.ends(), self.has);
                if !ends || !had {
                    self.come(look);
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
                self.come(look);
                self.sign(PICTURE, Is::Picture(id), look);
                let style = t.style(id);
                let side = |k: &str| {
                    let s = style.iter().find(|d| d.0 == k).and_then(|d| points(&d.1, 12.0)).map(|p| p * 4.0 / 3.0);
                    s.or_else(|| t.attr(id, k)?.trim_end_matches("px").parse().ok()).filter(|n| *n >= 0.0)
                };
                let which = t.attr(id, "src").and_then(|s| s.strip_prefix(OURS)?.parse().ok());
                self.out.pictures.push((self.n - 1, which, side("width"), side("height")));
                return;
            }
            _ => {}
        }
        let own = worn(t, id, look);
        let block = blocks(name);
        let row = self.row;
        if matches!(name, "td" | "th") {
            // The first one in a row begins no new cell.
            if self.n > self.row || self.has {
                (self.gap, self.has) = (Some(Is::Cell), false);
            }
        } else if block {
            self.edge();
            if name == "tr" {
                self.row = self.n;
                self.gap = self.gap.map(|_| Is::Line);
            }
        }
        if name == "li" {
            self.mark = Some((id, sign_of(t, id)));
        }
        for (n, k) in kids.iter().enumerate() {
            self.path.push((id, n));
            self.walk(*k, &own);
            self.path.pop();
        }
        if name == "li" {
            self.mark = None;
        }
        if block && !matches!(name, "td" | "th") {
            self.edge();
            if name == "tr" {
                self.gap = self.gap.map(|_| Is::Line);
                self.row = row;
            }
        }
    }
}
fn sign_of(t: &Tree, li: Id) -> String {
    let up = t.nodes[li].up;
    if t.name(up) != "ol" {
        return "• ".into();
    }
    let from: usize = t.attr(up, "start").and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = t.nodes[up].kids.iter().take_while(|k| **k != li).filter(|k| t.name(**k) == "li").count();
    format!("{}. ", from.saturating_add(n))
}
/// `11.0pt`, `14px`, `120%`: in points.
fn points(s: &str, now: f32) -> Option<f32> {
    let s = s.trim().to_ascii_lowercase();
    let words = [("xx-small", 7.0), ("x-small", 7.5), ("small", 10.0), ("medium", 12.0), ("large", 13.5), ("x-large", 18.0), ("xx-large", 24.0)];
    if let Some(w) = words.iter().find(|w| w.0 == s) {
        return Some(w.1);
    }
    let at = s.find(|c: char| c.is_ascii_alphabetic() || c == '%')?;
    let n: f32 = s[..at].trim().parse().ok()?;
    let k = match &s[at..] {
        "pt" => 1.0,
        "px" => 0.75,
        "em" => now,
        "rem" => 12.0,
        "%" => now / 100.0,
        "in" => 72.0,
        "cm" => 28.35,
        "mm" => 2.835,
        _ => return None,
    };
    Some(n * k).filter(|n| n.is_finite())
}
/// A colour as style sheets write it. `None`: it says nothing, or something nobody can see through.
fn colour(s: &str) -> Option<Color> {
    const NAMES: [(&str, u32); 24] = [
        ("black", 0),
        ("white", 0xffffff),
        ("red", 0xff0000),
        ("green", 0x8000),
        ("blue", 0xff),
        ("yellow", 0xffff00),
        ("gray", 0x808080),
        ("grey", 0x808080),
        ("silver", 0xc0c0c0),
        ("navy", 0x80),
        ("teal", 0x8080),
        ("maroon", 0x800000),
        ("purple", 0x800080),
        ("olive", 0x808000),
        ("lime", 0xff00),
        ("aqua", 0xffff),
        ("cyan", 0xffff),
        ("fuchsia", 0xff00ff),
        ("magenta", 0xff00ff),
        ("orange", 0xffa500),
        ("brown", 0xa52a2a),
        ("pink", 0xffc0cb),
        ("darkblue", 0x8b),
        ("darkgray", 0xa9a9a9),
    ];
    let s = s.trim().to_ascii_lowercase();
    if let Some(h) = s.strip_prefix('#') {
        return match h.len() {
            3 if h.is_ascii() => Color::parse(&h.chars().flat_map(|c| [c, c]).collect::<String>()),
            _ => Color::parse(h),
        };
    }
    if let Some(n) = s.strip_prefix("rgb").and_then(|r| r.trim_start_matches('a').trim().strip_prefix('(')?.strip_suffix(')')) {
        let v: Vec<f32> = n.split([',', ' ', '/']).filter(|p| !p.is_empty()).filter_map(|p| p.trim_end_matches('%').parse().ok()).collect();
        let [r, g, b, ..] = v[..] else { return None };
        let part = |n: f32| (n / 255.0).clamp(0.0, 1.0);
        return v.get(3).is_none_or(|a| *a > 0.02).then_some(Color { r: part(r), g: part(g), b: part(b), a: 1.0 });
    }
    NAMES.iter().find(|n| s == n.0).map(|n| rgb(n.1))
}
/// How letters look in there, given how they look around it.
fn worn(t: &Tree, id: Id, around: &Look) -> Look {
    let mut l = around.clone();
    let name = t.name(id);
    let mut under = false;
    match name {
        "a" if t.attr(id, "href").is_some() => {
            (l.link, under) = (true, true);
            l.colour = Some(rgb(0x0563c1));
        }
        "font" => {
            l.family = t.attr(id, "face").map_or(l.family, String::from);
            l.colour = t.attr(id, "color").and_then(colour).or(l.colour);
            let n = t.attr(id, "size").and_then(|s| s.parse::<usize>().ok()).and_then(|n| [7.5, 10.0, 12.0, 13.5, 18.0, 24.0, 36.0].get(n.wrapping_sub(1)).copied());
            l.size = n.unwrap_or(l.size);
        }
        "ins" => under = true,
        "cite" | "dfn" | "var" | "address" => l.italic = true,
        "code" | "pre" | "kbd" | "samp" | "tt" => (l.family, l.size) = ("Consolas,monospace".into(), l.size * 0.85),
        "small" | "sub" | "sup" => l.size *= 0.8,
        "big" => l.size *= 1.2,
        "mark" => l.back = Some(rgb(0xffff00)),
        _ => {}
    }
    l.back = t.attr(id, "bgcolor").and_then(colour).or(l.back);
    for (k, v) in of_tag(name).into_iter().chain(t.style(id)) {
        let low = v.to_ascii_lowercase();
        match k.as_str() {
            "font-weight" => l.bold = low.starts_with("bold") || low.parse::<f32>().is_ok_and(|n| n >= 600.0),
            "font-style" => l.italic = low.starts_with("italic") || low.starts_with("oblique"),
            "text-decoration" | "text-decoration-line" => {
                under = low.contains("underline");
                l.strike |= low.contains("line-through");
            }
            "color" => l.colour = colour(&v).or_else(|| if low == "inherit" { l.colour } else { None }),
            "background" | "background-color" => l.back = low.split_whitespace().find_map(colour).or(colour(&v)).or(l.back),
            "font-family" => l.family = v.replace(['"', '\''], ""),
            "font-size" => l.size = points(&v, around.size).unwrap_or(l.size),
            "font" => {
                l.bold |= low.contains("bold");
                l.italic |= low.contains("italic");
                let mut words = v.split(' ');
                if let Some(s) = words.by_ref().find_map(|w| points(w.split('/').next()?, around.size)) {
                    l.size = s;
                    let rest = words.collect::<Vec<_>>().join(" ").replace(['"', '\''], "");
                    if !rest.is_empty() {
                        l.family = rest;
                    }
                }
            }
            _ => {}
        }
    }
    l.under |= under;
    l.size = l.size.clamp(1.0, 400.0);
    l
}
fn decl(k: &str, v: String) -> (String, String) {
    (k.into(), v)
}
/// The same looks for a new text.
fn as_style(l: &Look) -> Vec<(String, String)> {
    let mut v = vec![decl("font-size", format!("{}pt", (l.size * 10.0).round() / 10.0))];
    let line = [(l.under && !l.link, "underline"), (l.strike, "line-through")].iter().filter(|x| x.0).map(|x| x.1).collect::<Vec<_>>().join(" ");
    let more = [
        ("font-family", l.family.clone()),
        ("font-weight", if l.bold { "bold".into() } else { String::new() }),
        ("font-style", if l.italic { "italic".into() } else { String::new() }),
        ("text-decoration", line),
        ("color", l.colour.filter(|_| !l.link).map(Color::hex).unwrap_or_default()),
    ];
    v.extend(more.into_iter().filter(|m| !m.1.is_empty()).map(|(k, s)| decl(k, s)));
    v
}

#[derive(Serialize, Deserialize)]
struct Packed {
    html: String,
    #[serde(default)]
    pictures: Vec<String>,
}

/// The kind of picture, by how its file begins. Other files are none.
fn kind(b: &[u8]) -> Option<&'static str> {
    [(&b"\x89PNG"[..], "png"), (b"\xff\xd8\xff", "jpeg"), (b"GIF8", "gif"), (b"BM", "bmp")].iter().find(|k| b.starts_with(k.0)).map(|k| k.1)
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
        let mut r = Rich { tree: Tree::read(html)?, pictures: vec![] };
        r.collect(|src| match src.strip_prefix("data:") {
            Some(d) => of_text(&d.split_once(";base64,")?.1.split_whitespace().collect::<String>()),
            None => file(src),
        });
        let s = r.seen();
        (!s.text.trim().is_empty()).then_some(r)
    }
    /// Take in the pictures. The ones from the internet stay there.
    fn collect(&mut self, get: impl Fn(&str) -> Option<Vec<u8>>) {
        let mut room = ROOM;
        for id in self.tree.all() {
            if self.tree.name(id) != "img" {
                continue;
            }
            let src = self.tree.attr(id, "src").unwrap_or("").to_string();
            let low = src.to_ascii_lowercase();
            if low.starts_with("http:") || low.starts_with("https:") {
                continue;
            }
            match get(&src).filter(|b| kind(b).is_some() && b.len() <= room) {
                Some(b) => {
                    room -= b.len();
                    let n = self.keep(b);
                    self.tree.set_attr(id, "src", format!("{OURS}{n}"));
                }
                None => self.tree.cut(id),
            }
        }
    }
    fn keep(&mut self, b: Vec<u8>) -> usize {
        self.pictures.iter().position(|p| **p == b).unwrap_or_else(|| {
            self.pictures.push(Arc::new(b));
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
        let mut w = Walk { t: &self.tree, out: Seen::default(), n: 0, gap: None, has: false, mark: None, row: 0, path: vec![] };
        w.walk(0, &Look::default());
        w.out
    }
    pub fn text(&self) -> String {
        self.seen().text
    }
    /// The letters alone, for programs that know nothing else.
    pub fn letters(&self) -> String {
        self.text().replace(PICTURE, "").trim().to_string()
    }
    /// What goes to the clipboard, with everything in it.
    pub fn html(&self) -> String {
        let mut out = self.tree.html();
        for (n, p) in self.pictures.iter().enumerate() {
            let from = format!("src=\"{OURS}{n}\"");
            if out.contains(&from) {
                out = out.replace(&from, &format!("src=\"data:image/{};base64,{}\"", kind(p).unwrap_or("png"), as_text(p)));
            }
        }
        out
    }
    /// As it is kept.
    pub fn pack(&self) -> String {
        let html = self.tree.html();
        let used = |n: usize| html.contains(&format!("src=\"{OURS}{n}\""));
        let pictures = self.pictures.iter().enumerate().map(|(n, p)| if used(n) { as_text(p) } else { String::new() }).collect();
        serde_json::to_string(&Packed { html, pictures }).unwrap_or_default()
    }
    pub fn unpack(s: &str) -> Option<Rich> {
        let p: Packed = serde_json::from_str(s).ok()?;
        let all: Vec<_> = p.pictures.iter().map(|t| of_text(t)).collect();
        let mut r = Rich { tree: Tree::read(&p.html)?, pictures: vec![] };
        r.collect(|src| all.get(src.strip_prefix(OURS)?.parse::<usize>().ok()?)?.clone());
        Some(r)
    }

    // Writing in it.

    fn block(&self, id: Id) -> Id {
        self.tree.ups(id).find(|u| self.tree.is_block(*u)).unwrap_or(0)
    }
    fn cell(&self, id: Id) -> Id {
        self.tree.ups(id).find(|u| matches!(self.tree.name(*u), "td" | "th")).unwrap_or(0)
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
    /// Write in the text `id`. New lines are breaks in the same paragraph.
    fn write(&mut self, id: Id, at: usize, text: &str) {
        let text: String = text.replace("\r\n", "\n").replace('\t', "\u{a0}\u{a0}\u{a0}\u{a0}").chars().filter(|c| *c != PICTURE && (*c == '\n' || !c.is_control())).collect();
        if !text.contains('\n') {
            return self.tree.text_mut(id).unwrap().insert_str(at, &text);
        }
        self.split(id, at);
        let mut on = id;
        for (n, l) in text.split('\n').enumerate() {
            if n > 0 {
                let br = self.tree.new_node(tag("br"));
                self.tree.after(br, on);
                on = br;
            }
            let t = self.tree.new_node(What::Text(l.into()));
            self.tree.after(t, on);
            on = t;
        }
        if text.ends_with('\n') {
            // The last break of a paragraph is not seen, unless there is one more.
            let s = self.seen();
            let br = self.tree.nodes[self.tree.nodes[on].up].kids.iter().copied().take_while(|k| *k != on).last().unwrap();
            if !s.is.contains(&Is::Break(br)) {
                let more = self.tree.new_node(tag("br"));
                self.tree.after(more, on);
            }
        }
    }
    fn insert(&mut self, at: usize, text: &str) {
        if text.is_empty() {
            return;
        }
        let s = self.seen();
        let (on, n) = self.spot(&s, at.min(s.is.len()));
        self.write(on, n, text);
    }
    /// A text to write in, for the caret at that place.
    fn spot(&mut self, s: &Seen, at: usize) -> (Id, usize) {
        let new = |r: &mut Rich| r.tree.new_node(What::Text(String::new()));
        if let Some(e) = s.empty.iter().find(|e| e.0 == at) {
            let n = new(self);
            self.tree.before(n, e.1);
            return (n, 0);
        }
        if at > 0 && !s.begins(at) {
            let link = |r: &Rich, id: Id| r.tree.ups(id).find(|u| r.tree.name(*u) == "a");
            let (id, end) = match s.is[at - 1] {
                Is::Letter(id, n) => (id, n + self.tree.text(id).and_then(|t| t[n..].chars().next()).map_or(0, char::len_utf8)),
                Is::Picture(id) => (id, 0),
                _ => unreachable!("a line begins there"),
            };
            // After a link one writes something else.
            let next = match s.is.get(at) {
                Some(Is::Letter(n, _) | Is::Picture(n)) => link(self, *n),
                _ => None,
            };
            if let Some(a) = link(self, id).filter(|a| next != Some(*a)) {
                let n = new(self);
                self.tree.after(n, a);
                return (n, 0);
            }
            if matches!(s.is[at - 1], Is::Picture(_)) {
                let n = new(self);
                self.tree.after(n, id);
                return (n, 0);
            }
            return (id, end);
        }
        for i in &s.is[at..] {
            match *i {
                Is::Letter(id, n) => return (id, n),
                Is::Picture(id) | Is::Break(id) => {
                    let n = new(self);
                    self.tree.before(n, id);
                    return (n, 0);
                }
                _ => {}
            }
        }
        let n = new(self);
        self.tree.last(n, 0);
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
            self.tree.nodes[0].kids.clone().into_iter().for_each(|k| self.tree.cut(k));
            return;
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
            hold = [a, b].iter().find_map(|n| s.empty.iter().find(|e| e.0 == *n)).map(|e| e.1);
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
                    let end = n + self.tree.text(id).and_then(|t| t[n..].chars().next()).map_or(0, char::len_utf8);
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
            gone.extend(s.empty.iter().filter(|e| (a..=b).contains(&e.0) && Some(e.1) != hold).map(|e| e.1));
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
        let after: Vec<Id> = self.tree.nodes[a].kids[self.tree.index(ha) + 1..].to_vec();
        for k in after {
            if self.tree.name(k) != "br" {
                break;
            }
            self.tree.cut(k);
        }
        let run: Vec<Id> = self.tree.nodes[b].kids[self.tree.index(tb)..].iter().copied().take_while(|k| !self.tree.is_block(*k)).collect();
        // What came after it in the same paragraph is still on a line of its own.
        let rest = self.tree.ups(t).any(|u| u == a).then(|| self.top(t, a)).and_then(|p| self.tree.nodes[a].kids.get(self.tree.index(p) + 1).copied()).filter(|n| !self.tree.is_block(*n));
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
    pub fn replace(&mut self, a: usize, b: usize, text: &str) {
        let s = self.seen();
        if a == 0 && b >= s.is.len() && !s.is.is_empty() && !text.is_empty() {
            // Nothing is left to look like, so it looks like what was there.
            let look = s.looks.iter().find(|l| !matches!(s.is[l.0], Is::Mark(_))).map(|l| l.2.clone()).unwrap_or_default();
            self.remove(0, b);
            let n = self.tree.new_node(tag(if text.contains('\n') { "div" } else { "span" }));
            self.tree.set_style(n, &as_style(&look));
            self.tree.last(n, 0);
            let t = self.tree.new_node(What::Text(String::new()));
            self.tree.last(t, n);
            return self.write(t, 0, text);
        }
        self.remove(a, b);
        self.insert(a, text);
    }
    /// The text was changed to `new`, with the caret where that happened. Gives back what was written into it, and where the caret
    /// is now: what belongs to a table or a list may still be there.
    pub fn follow(&mut self, new: &str, caret: usize) -> ((usize, usize), usize) {
        let (old, new): (Vec<char>, Vec<char>) = (self.text().chars().collect(), new.chars().collect());
        let after = new.len() - caret.min(new.len());
        let tail = old.iter().rev().zip(new.iter().rev()).take(after).take_while(|(a, b)| a == b).count();
        let head = old.iter().zip(&new).take(old.len().min(new.len()) - tail).take_while(|(a, b)| a == b).count();
        if old != new {
            self.replace(head, old.len() - tail, &new[head..new.len() - tail].iter().collect::<String>());
        }
        let now = self.text().chars().count();
        let end = now.saturating_sub(tail);
        ((end.saturating_sub(new.len() - tail - head), end), now.saturating_sub(after.min(now)).max(end.min(now)).min(now))
    }
    /// A part of it by itself.
    pub fn part(&self, a: usize, b: usize) -> Rich {
        let mut r = self.clone();
        r.remove(b, usize::MAX);
        r.remove(0, a);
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
                let n = self.keep(b.to_vec());
                tree.set_attr(id, "src", format!("{OURS}{n}"));
            }
        }
        let (text, n) = self.spot(&s, at.min(s.is.len()));
        self.split(text, n);
        let mut on = text;
        if tree.nodes[0].kids.iter().any(|k| tree.is_block(*k)) {
            // Paragraphs go between two halves of the one that was there.
            loop {
                let up = self.tree.nodes[on].up;
                if up == 0 || self.tree.is_block(up) && !matches!(self.tree.name(up), "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
                    break;
                }
                let rest = self.tree.nodes[up].kids[self.tree.index(on) + 1..].to_vec();
                let half = self.tree.new_node(self.tree.nodes[up].what.clone());
                self.tree.after(half, up);
                rest.into_iter().for_each(|k| self.tree.last(k, half));
                on = up;
            }
        }
        let first = on;
        for k in tree.nodes[0].kids.clone() {
            let k = self.tree.graft(&tree, k);
            self.tree.after(k, on);
            on = k;
        }
        for e in [Some(first), self.tree.nodes[self.tree.nodes[on].up].kids.get(self.tree.index(on) + 1).copied()].into_iter().flatten() {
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
                let end = n + self.tree.text(id).and_then(|t| t[n..].chars().next()).map_or(0, char::len_utf8);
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
            let kids = self.tree.nodes[p].kids.clone();
            for (part, before) in [(&kids[..at], true), (&kids[at + 1..], false)] {
                if part.is_empty() {
                    continue;
                }
                let n = self.tree.new_node(self.tree.nodes[p].what.clone());
                if before {
                    self.tree.before(n, p);
                } else {
                    self.tree.after(n, p);
                }
                part.iter().for_each(|k| self.tree.last(*k, n));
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
                    let was = all.iter().position(|d| d.0 == "text-decoration").map(|n| all.remove(n).1).filter(|v| v != "none");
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
            let says = style.iter().find(|d| d.0.starts_with("text-decoration")).map(|d| d.1.to_ascii_lowercase());
            let tag_has = of_tag(&name).iter().any(|d| d.1 == line) || line == "underline" && (name == "ins" || name == "a");
            if !(says.as_ref().is_some_and(|s| s.contains(line)) || says.is_none() && tag_has) {
                continue;
            }
            self.alone(id, u);
            let rest = says.unwrap_or_default().split_whitespace().filter(|w| *w != line && *w != "none").collect::<Vec<_>>().join(" ");
            let mut all: Vec<_> = style.into_iter().filter(|d| !d.0.starts_with("text-decoration")).collect();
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
                    self.tree.nodes[b].kids.clone().into_iter().for_each(|k| self.tree.last(k, a));
                    self.tree.cut(b);
                } else {
                    n += 1;
                }
            }
        }
    }
    /// How a letter written there would look.
    pub fn at(&self, caret: usize) -> Look {
        let s = self.seen();
        let n = if caret > 0 && !s.begins(caret) { caret - 1 } else { caret };
        let mut l = s.look(n).or_else(|| s.look(caret.saturating_sub(1))).cloned().unwrap_or_default();
        if l.link && s.look(caret).is_none_or(|n| !n.link) {
            (l.link, l.under, l.colour) = (false, false, None);
        }
        l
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
        assert_eq!(r.text(), "a\t\nd", "an empty cell to write in");
        r.replace(2, 2, "x");
        assert_eq!(r.text(), "a\tx\nd");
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
