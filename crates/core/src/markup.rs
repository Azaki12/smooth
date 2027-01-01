//! What other programs put on the clipboard as HTML, as a tree: without anything that runs or that only its own program understands,
//! and with the rules of its style sheet written where they apply, so that every piece of it looks the same anywhere.
use crate::signs::{named, numbered, Face, Sign};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

pub type Id = usize;
/// Of something that is not in the tree any more.
pub const NOWHERE: Id = usize::MAX;
/// Deeper than that nobody nests anything on purpose.
const DEEP: usize = 90;
/// More pieces than that are a whole book.
const MOST: usize = 250_000;
/// Nobody waits longer than that for the looks of a text. What is built for looking for mistakes is many times slower.
const LONGEST: Duration = Duration::from_secs(if cfg!(debug_assertions) { 60 } else { 10 });
/// What the style sheets may write into all pieces together, in bytes.
const SHEETS: usize = 64 << 20;
/// Rules, and what is said in one of them or in one piece.
const RULES: usize = 3000;
const SAYS: usize = 120;

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Text(String),
    Tag { name: String, attrs: Vec<(String, String)> },
}
#[derive(Clone, Debug)]
pub struct Node {
    pub up: Id,
    pub kids: Vec<Id>,
    pub what: What,
    /// Where it was among the others there, so that nobody has to look far.
    at: usize,
}
/// The first node holds all the others.
#[derive(Clone, Debug)]
pub struct Tree {
    pub nodes: Vec<Node>,
    /// How far the last one that was looked for had moved. The next one has mostly gone just as far.
    moved: isize,
}
impl Default for Tree {
    fn default() -> Self {
        Tree { nodes: vec![Node { up: NOWHERE, kids: vec![], what: tag(""), at: 0 }], moved: 0 }
    }
}
pub fn tag(name: &str) -> What {
    What::Tag { name: name.into(), attrs: vec![] }
}

const BLOCKS: &str = " p div h1 h2 h3 h4 h5 h6 ul ol li table tbody thead tfoot tr td th blockquote pre hr dl dt dd center section article header footer aside nav main address form fieldset figure figcaption caption details summary html body ";
const VOID: &str = " br img hr col wbr area input embed source track base meta link param ";
/// These go, and everything in them.
const GONE: &str = " script style title head meta link base xml object iframe template noscript svg math canvas video audio input select textarea button embed param source track area map wbr frame frameset noframes bgsound layer ilayer applet portal ";
/// What may stand in the head of a page. With anything else it is over.
const HEAD: &str = " html head title meta link base style script noscript template object ";
/// Blank text between the parts of a table is none.
const PARTS: &str = " table tbody thead tfoot tr colgroup ";
const KEPT: &str = " style href src width height alt title border cellpadding cellspacing align valign bgcolor color face size colspan rowspan dir lang type start value nowrap ";
/// What a text takes over from whatever it is in.
const PASSED_ON: &str = " color font-family font-size font-weight font-style text-decoration text-decoration-line background background-color font ";
fn among(list: &str, name: &str) -> bool {
    !name.is_empty() && !name.contains(' ') && list.contains(&format!(" {name} "))
}
pub(crate) fn cells(name: &str) -> bool {
    among(PARTS, name)
}
pub fn blocks(name: &str) -> bool {
    name.is_empty() || among(BLOCKS, name)
}

impl Tree {
    pub fn name(&self, id: Id) -> &str {
        match &self.nodes[id].what {
            What::Tag { name, .. } => name,
            What::Text(_) => "#",
        }
    }
    pub fn text(&self, id: Id) -> Option<&str> {
        match &self.nodes[id].what {
            What::Text(t) => Some(t),
            What::Tag { .. } => None,
        }
    }
    pub fn text_mut(&mut self, id: Id) -> Option<&mut String> {
        match &mut self.nodes[id].what {
            What::Text(t) => Some(t),
            What::Tag { .. } => None,
        }
    }
    pub fn attr(&self, id: Id, key: &str) -> Option<&str> {
        match &self.nodes[id].what {
            What::Tag { attrs, .. } => attrs.iter().find(|a| a.0 == key).map(|a| a.1.as_str()),
            What::Text(_) => None,
        }
    }
    /// An empty value takes it away.
    pub fn set_attr(&mut self, id: Id, key: &str, value: String) {
        if let What::Tag { attrs, .. } = &mut self.nodes[id].what {
            attrs.retain(|a| a.0 != key);
            if !value.is_empty() {
                attrs.push((key.into(), value));
            }
        }
    }
    pub fn rename(&mut self, id: Id, to: &str) {
        if let What::Tag { name, .. } = &mut self.nodes[id].what {
            *name = to.into();
        }
    }
    pub fn style(&self, id: Id) -> Vec<(String, String)> {
        self.attr(id, "style").map(decls).unwrap_or_default()
    }
    pub fn set_style(&mut self, id: Id, all: &[(String, String)]) {
        self.set_attr(id, "style", css(all));
    }
    pub fn is_block(&self, id: Id) -> bool {
        self.text(id).is_none() && blocks(self.name(id))
    }
    pub fn there(&self, id: Id) -> bool {
        id == 0 || self.nodes[id].up != NOWHERE
    }
    pub fn index(&mut self, id: Id) -> usize {
        let (at, moved) = (self.nodes[id].at, self.moved);
        let Some(kids) = self.nodes.get(self.nodes[id].up).map(|p| &p.kids) else { return 0 };
        let here = |n: isize| usize::try_from(n).ok().filter(|n| kids.get(*n) == Some(&id));
        let near = at as isize + moved;
        let found = here(near).or_else(|| (0..=kids.len() as isize).find_map(|d| here(near - d).or_else(|| here(near + d)))).or_else(|| kids.iter().position(|k| *k == id)).unwrap_or(0);
        self.moved = found as isize - at as isize;
        found
    }
    pub fn new_node(&mut self, what: What) -> Id {
        self.nodes.push(Node { up: NOWHERE, kids: vec![], what, at: 0 });
        self.nodes.len() - 1
    }
    pub fn place(&mut self, id: Id, up: Id, at: usize) {
        self.cut(id);
        let at = at.min(self.nodes[up].kids.len());
        self.nodes[up].kids.insert(at, id);
        (self.nodes[id].up, self.nodes[id].at) = (up, at);
    }
    pub fn last(&mut self, id: Id, up: Id) {
        self.place(id, up, usize::MAX);
    }
    pub fn before(&mut self, id: Id, other: Id) {
        self.cut(id);
        let at = self.index(other);
        self.place(id, self.nodes[other].up, at);
    }
    pub fn after(&mut self, id: Id, other: Id) {
        self.cut(id);
        let at = self.index(other) + 1;
        self.place(id, self.nodes[other].up, at);
    }
    pub fn cut(&mut self, id: Id) {
        if self.nodes[id].up == NOWHERE {
            return;
        }
        let at = self.index(id);
        let up = std::mem::replace(&mut self.nodes[id].up, NOWHERE);
        self.nodes[up].kids.remove(at);
    }
    /// Take out those that are in `up` from `a` to `b`, and put them in there at another place.
    pub fn take(&mut self, up: Id, a: usize, b: usize) -> Vec<Id> {
        let out: Vec<Id> = self.nodes[up].kids.drain(a..b).collect();
        out.iter().for_each(|k| self.nodes[*k].up = NOWHERE);
        out
    }
    /// Put some that are nowhere in there.
    pub fn put(&mut self, all: Vec<Id>, up: Id, at: usize) {
        for (n, k) in all.iter().enumerate() {
            (self.nodes[*k].up, self.nodes[*k].at) = (up, at + n);
        }
        self.nodes[up].kids.splice(at..at, all);
    }
    /// Only what is in it stays.
    pub fn unwrap(&mut self, id: Id) {
        let (up, at) = (self.nodes[id].up, self.index(id));
        let kids = self.take(id, 0, self.nodes[id].kids.len());
        self.cut(id);
        self.put(kids, up, at);
    }
    /// What it is in, from the inside out, without the first of all.
    pub fn ups(&self, id: Id) -> impl Iterator<Item = Id> + '_ {
        std::iter::successors(Some(id), |i| Some(self.nodes[*i].up)).skip(1).take_while(|i| *i != NOWHERE && *i != 0)
    }
    pub fn all(&self) -> Vec<Id> {
        let (mut out, mut left) = (vec![], vec![0]);
        while let Some(i) = left.pop() {
            out.push(i);
            left.extend(self.nodes[i].kids.iter().rev());
        }
        out
    }
    /// Whether there is anything to see in it.
    pub fn full(&self, id: Id) -> bool {
        let mut left = vec![id];
        while let Some(i) = left.pop() {
            match &self.nodes[i].what {
                What::Text(t) if !t.is_empty() => return true,
                What::Tag { name, .. } if matches!(name.as_str(), "img" | "br" | "hr") => return true,
                _ => left.extend(&self.nodes[i].kids),
            }
        }
        false
    }
    /// A copy of a part of another one.
    pub fn graft(&mut self, from: &Tree, id: Id) -> Id {
        let new = self.new_node(from.nodes[id].what.clone());
        let kids = from.nodes[id].kids.iter().map(|k| self.graft(from, *k)).collect();
        self.put(kids, new, 0);
        new
    }

    pub fn html(&self) -> String {
        self.html_with(&|_| None)
    }
    /// `src`: what to write instead of the address of a picture.
    pub fn html_with(&self, src: &dyn Fn(&str) -> Option<String>) -> String {
        let mut w = Writing { out: String::new(), space: true, last: None, src };
        self.nodes[0].kids.iter().for_each(|k| self.write(*k, &mut w));
        w.edge();
        w.out
    }
    fn write(&self, id: Id, w: &mut Writing<'_>) {
        match &self.nodes[id].what {
            What::Text(t) => {
                for c in t.chars() {
                    w.last = None;
                    match c {
                        '&' => w.out.push_str("&amp;"),
                        '<' => w.out.push_str("&lt;"),
                        '>' => w.out.push_str("&gt;"),
                        '\u{a0}' => w.out.push_str("&nbsp;"),
                        // As Word writes it, which reads it as a tab again. Others see its width.
                        '\t' => w.out.push_str("<span style=\"mso-tab-count:1\">&nbsp;&nbsp;&nbsp;&nbsp;</span>"),
                        ' ' if w.space => w.out.push_str("&nbsp;"),
                        ' ' => {
                            w.last = Some(w.out.len());
                            w.out.push(' ');
                        }
                        c => w.out.push(c),
                    }
                    w.space = c == ' ' && !w.space;
                }
            }
            What::Tag { name, attrs } => {
                let block = blocks(name);
                if block || name == "br" {
                    w.edge();
                }
                w.out.push('<');
                w.out.push_str(name);
                for (k, v) in attrs {
                    let other = (k == "src").then(|| (w.src)(v)).flatten();
                    let v = other.as_ref().unwrap_or(v);
                    w.out.extend([" ", k, "=\"", &v.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;"), "\""]);
                }
                w.out.push('>');
                if !among(VOID, name) {
                    self.nodes[id].kids.iter().for_each(|k| self.write(*k, w));
                    if block {
                        w.edge();
                    }
                    w.out.extend(["</", name, ">"]);
                }
                if name == "img" {
                    (w.space, w.last) = (false, None);
                }
            }
        }
    }

    /// `None` if there is more of it than anybody wants to keep, or reading it would take too long.
    pub fn read(html: &str) -> Option<Tree> {
        Tree::within(html, &mut Pace { most: MOST, spent: 0, until: Instant::now() + LONGEST, sheets: SHEETS })
    }
    /// The same for what was written here and is known to be no more than that.
    pub(crate) fn again(html: &str) -> Option<Tree> {
        Tree::within(html, &mut Pace { most: MOST * 4, spent: 0, until: Instant::now() + LONGEST * 3, sheets: usize::MAX })
    }
    fn within(html: &str, pace: &mut Pace) -> Option<Tree> {
        let mut t = Tree::default();
        let css = t.grow(html, pace)?;
        t.dress(rules(&css), pace)?;
        t.only_copied();
        t.sift(0, pace)?;
        t.signs(0);
        let mut flow = Flow { space: true, last: None, word: false };
        t.settle(0, How { white: White::Normal, case: Case::AsIs }, &mut flow, pace)?;
        t.end(&mut flow);
        t.empty();
        Some(t)
    }
    /// Read the tags. Gives back the style sheets.
    fn grow(&mut self, html: &str, pace: &mut Pace) -> Option<String> {
        let (mut open, mut sheets, mut s) = (vec![0], String::new(), html);
        while !s.is_empty() {
            let on = *open.last().unwrap();
            let Some(at) = s.find('<') else {
                self.say(on, s);
                break;
            };
            if at > 0 {
                self.say(on, &s[..at]);
                s = &s[at..];
            }
            pace.step(self)?;
            if let Some(rest) = s.strip_prefix("<!--") {
                let end = rest.find("-->");
                let mark = match end.map(|e| rest[..e].trim()) {
                    Some("StartFragment") => "!from",
                    Some("EndFragment") => "!to",
                    _ => "",
                };
                if !mark.is_empty() {
                    let n = self.new_node(tag(mark));
                    self.last(n, on);
                }
                s = end.map_or("", |e| &rest[e + 3..]);
                continue;
            }
            let next = s[1..].chars().next();
            if matches!(next, Some('!' | '?')) {
                s = s.find('>').map_or("", |e| &s[e + 1..]);
                continue;
            }
            if next == Some('/') {
                let end = s.find('>').unwrap_or(s.len());
                let name = s[2..end.max(2)].trim().to_ascii_lowercase();
                // Nothing in a cell closes something around the table.
                let stop = if matches!(name.as_str(), "table" | "tr" | "tbody" | "thead" | "tfoot" | "td" | "th" | "body" | "html") {
                    0
                } else {
                    open.iter().rposition(|i| matches!(self.name(*i), "td" | "th")).map_or(0, |n| n + 1)
                };
                if let Some(n) = open.iter().rposition(|i| self.name(*i) == name).filter(|n| *n > 0 && *n >= stop) {
                    open.truncate(n);
                }
                s = s.get(end + 1..).unwrap_or("");
                continue;
            }
            if !next.is_some_and(|c| c.is_ascii_alphabetic()) {
                self.say(on, "<");
                s = &s[1..];
                continue;
            }
            let (name, attrs, closed, rest) = one_tag(s);
            s = rest;
            self.close_for(&name, &mut open);
            if matches!(name.as_str(), "style" | "script" | "title" | "textarea") {
                let end = find_end(s, &name);
                if name == "style" {
                    sheets.push_str(&s[..end]);
                    sheets.push('\n');
                }
                s = &s[end..];
                s = s.find('>').map_or("", |e| &s[e + 1..]);
                continue;
            }
            let on = *open.last().unwrap();
            let leaf = closed && name.contains(':') || among(VOID, &name);
            let n = self.new_node(What::Tag { name, attrs });
            self.last(n, on);
            if !leaf && open.len() < DEEP {
                open.push(n);
            }
        }
        pace.fits(self)?;
        Some(sheets)
    }
    fn say(&mut self, on: Id, raw: &str) {
        if cells(self.name(on)) && raw.bytes().all(|b| b.is_ascii_whitespace()) {
            return;
        }
        let t = plain(raw);
        // One text beside another is one text.
        if let Some(l) = self.nodes[on].kids.last().copied().and_then(|k| self.text_mut(k)) {
            return l.push_str(&t);
        }
        let n = self.new_node(What::Text(t));
        self.last(n, on);
    }
    /// Close what ends by itself where `name` begins.
    fn close_for(&self, name: &str, open: &mut Vec<Id>) {
        if let Some(n) = open.iter().take(4).position(|i| self.name(*i) == "head").filter(|_| !among(HEAD, name)) {
            open.truncate(n);
        }
        let (ends, until): (&[&str], &[&str]) = match name {
            "li" => (&["li"], &["ul", "ol", "td", "th"]),
            "td" | "th" => (&["td", "th"], &["tr", "table"]),
            "tr" => (&["tr"], &["table"]),
            _ if blocks(name) => (&["p"], &["td", "th", "table"]),
            _ => return,
        };
        let from = open.iter().rposition(|i| until.contains(&self.name(*i))).map_or(1, |n| n + 1);
        if let Some(n) = open.iter().skip(from).position(|i| ends.contains(&self.name(*i))) {
            open.truncate(from + n);
        }
    }
    /// Write the rules of the style sheet into what they are for.
    fn dress(&mut self, rules: Rules, pace: &mut Pace) -> Option<()> {
        if rules.is_empty() {
            return Some(());
        }
        // Most pieces are like many others.
        let mut done: HashMap<(String, String, String), String> = HashMap::new();
        for id in 1..self.nodes.len() {
            let What::Tag { name, attrs } = &self.nodes[id].what else { continue };
            let get = |k: &str| attrs.iter().find(|a| a.0 == k).map_or("", |a| a.1.as_str());
            let key = (name.clone(), get("class").to_ascii_lowercase(), get("style").to_string());
            pace.step(self)?;
            let css = match done.get(&key) {
                Some(css) => css.clone(),
                None => {
                    let classes: Vec<&str> = key.1.split_whitespace().take(20).collect();
                    let of = |t: &str, c: &str| rules.get(&(t.to_string(), c.to_string())).into_iter().flatten().map(|r| (r.0, (&r.1, &r.2))).collect::<Vec<_>>();
                    let (mut all, by_class): (Vec<_>, _) = (of(&key.0, ""), [classes.iter().flat_map(|c| of("", c)).collect::<Vec<_>>(), classes.iter().flat_map(|c| of(&key.0, c)).collect()]);
                    all.sort_by_key(|r| r.0);
                    for mut more in by_class {
                        more.sort_by_key(|r| r.0);
                        all.extend(more);
                    }
                    if all.is_empty() {
                        continue;
                    }
                    let own = decls(&key.2);
                    let css = css(&merged(all.into_iter().map(|r| r.1).chain(own.iter().map(|d| (&d.0, &d.1))).map(|(k, v)| (k.clone(), v.clone())).collect()));
                    done.insert(key, css.clone());
                    css
                }
            };
            pace.sheets = pace.sheets.checked_sub(css.len())?;
            self.set_attr(id, "style", css);
        }
        Some(())
    }
    /// What was copied is between two marks, and the rest only says where it was.
    fn only_copied(&mut self) {
        let all = self.all();
        let find = |t: &Tree, m: &str| all.iter().copied().find(|i| t.name(*i) == m);
        if let (Some(a), Some(b)) = (find(self, "!from"), find(self, "!to")) {
            let up = self.nodes[a].up;
            let table = matches!(self.name(up), "table" | "tbody" | "thead" | "tr");
            if up == self.nodes[b].up && !table && !matches!(self.name(up), "" | "body" | "html") {
                let (i, j) = (self.index(a), self.index(b));
                let kids: Vec<Id> = self.nodes[up].kids.get(i + 1..j).map(<[Id]>::to_vec).unwrap_or_default();
                if i >= j {
                    return;
                }
                // It keeps the looks it had from there.
                let mut around: Vec<(String, String)> = vec![];
                for u in std::iter::once(up).chain(self.ups(up)) {
                    let more = passed_on(&self.style(u)).into_iter().chain(of_tag(self.name(u)));
                    more.for_each(|d| {
                        if !around.iter().any(|x| x.0 == d.0) {
                            around.push(d)
                        }
                    });
                }
                let holds = if kids.iter().any(|k| self.is_block(*k)) { "div" } else { "span" };
                self.take(up, i + 1, j);
                self.take(0, 0, self.nodes[0].kids.len());
                let on = if around.is_empty() {
                    0
                } else {
                    let n = self.new_node(tag(holds));
                    self.set_style(n, &around);
                    self.last(n, 0);
                    n
                };
                self.put(kids, on, 0);
            }
        }
    }
    /// Leave out what nobody else understands, what nobody sees, what runs, and what leads to places it should not.
    fn sift(&mut self, id: Id, pace: &mut Pace) -> Option<()> {
        let kids = std::mem::take(&mut self.nodes[id].kids);
        let mut out = Vec::with_capacity(kids.len());
        for k in kids {
            pace.step(self)?;
            if self.text(k).is_some() {
                out.push(k);
                continue;
            }
            let name = self.name(k).to_string();
            let mut says = self.style(k);
            if among(GONE, &name) || name.starts_with('!') || self.attr(k, "hidden").is_some() || unseen(&says) {
                self.nodes[k].up = NOWHERE;
                continue;
            }
            self.sift(k, pace)?;
            says.retain(|(k, v)| allowed(k, v));
            self.set_style(k, &says);
            if let What::Tag { attrs, .. } = &mut self.nodes[k].what {
                attrs.retain(|(k, v)| {
                    let to: String = v.chars().filter(|c| !c.is_whitespace() && !c.is_control()).take(12).collect::<String>().to_ascii_lowercase();
                    among(KEPT, k) && (k != "src" || name == "img") && !(k == "href" && ["javascript:", "vbscript:", "data:"].iter().any(|b| to.starts_with(b)))
                });
            }
            let odd = !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
            if matches!(name.as_str(), "html" | "body") && (self.attr(k, "dir").is_some() || says.iter().any(|d| d.0 == "direction" || among(PASSED_ON, &d.0))) {
                let side = |d: &(String, String)| d.0 == "direction" || among(PASSED_ON, &d.0);
                says.retain(side);
                self.rename(k, "div");
                self.set_style(k, &says);
                if let What::Tag { attrs, .. } = &mut self.nodes[k].what {
                    attrs.retain(|a| matches!(a.0.as_str(), "dir" | "style"));
                }
            } else if matches!(name.as_str(), "html" | "body") || odd || name == "a" && self.attr(k, "href").is_none() {
                self.nodes[k].up = NOWHERE;
                let more = std::mem::take(&mut self.nodes[k].kids);
                more.iter().for_each(|m| self.nodes[*m].up = id);
                out.extend(more);
                continue;
            }
            out.push(k);
        }
        for (n, k) in out.iter().enumerate() {
            self.nodes[*k].at = n;
        }
        self.nodes[id].kids = out;
        Some(())
    }
    /// Signs of lists, smileys and telephones come as letters of typefaces where letters are something else.
    fn signs(&mut self, id: Id) {
        if let Some(face) = self.face(id) {
            let mut texts = vec![];
            let mut left = vec![id];
            while let Some(i) = left.pop() {
                texts.extend(self.text(i).is_some().then_some(i));
                left.extend(self.nodes[i].kids.iter().copied().filter(|k| !self.says_family(*k)));
            }
            let any = texts.iter().any(|t| self.text(*t).is_some_and(|t| t.chars().any(|c| matches!(face.sign(c), Sign::Is(_)))));
            if any {
                let family = self.unface(id);
                texts.into_iter().for_each(|t| self.translate(t, face, &family));
            }
        }
        for k in self.nodes[id].kids.clone() {
            self.signs(k);
        }
    }
    fn says_family(&self, id: Id) -> bool {
        self.attr(id, "face").is_some() || self.attr(id, "style").is_some_and(|s| decls(s).iter().any(|d| d.0 == "font-family" || d.0 == "font"))
    }
    fn face(&self, id: Id) -> Option<Face> {
        let style = self.attr(id, "style").filter(|s| s.contains("font")).map(decls).unwrap_or_default();
        let said = style.iter().rev().find_map(|d| match d.0.as_str() {
            "font-family" => Some(d.1.clone()),
            "font" => font(&d.1).map(|f| f.family),
            _ => None,
        });
        Face::of(&said.or_else(|| self.attr(id, "face").map(String::from))?)
    }
    /// Take the typeface away, and only that. Gives back its name.
    fn unface(&mut self, id: Id) -> String {
        let mut all = vec![];
        let mut family = self.attr(id, "face").unwrap_or("").to_string();
        for d in self.style(id) {
            match d.0.as_str() {
                "font-family" => family = d.1,
                "font" => {
                    let Some(f) = font(&d.1) else { continue };
                    family = f.family;
                    all.extend([("font-style", f.style), ("font-weight", f.weight), ("font-size", f.size)].map(|(k, v)| (k.to_string(), v)));
                }
                _ => all.push(d),
            }
        }
        self.set_attr(id, "face", String::new());
        self.set_style(id, &all);
        family
    }
    fn translate(&mut self, id: Id, face: Face, family: &str) {
        let mut parts: Vec<(bool, String)> = vec![];
        for c in self.text(id).unwrap_or("").chars() {
            let (only, c) = match face.sign(c) {
                Sign::Is(c) => (false, c),
                Sign::Only => (true, c),
                Sign::Other => (false, c),
            };
            match parts.last_mut().filter(|p| p.0 == only) {
                Some(p) => p.1.push(c),
                None => parts.push((only, c.into())),
            }
        }
        let mut on = id;
        for (n, (only, t)) in parts.into_iter().enumerate() {
            if n == 0 && !only {
                *self.text_mut(id).unwrap() = t;
                continue;
            }
            if n == 0 {
                self.text_mut(id).unwrap().clear();
            }
            let mut new = self.new_node(What::Text(t));
            if only {
                let hold = self.new_node(tag("span"));
                self.set_style(hold, &[("font-family".into(), family.into())]);
                self.last(new, hold);
                new = hold;
            }
            self.after(new, on);
            on = new;
        }
    }
    /// A space at the end of a line is not seen.
    fn end(&mut self, flow: &mut Flow) {
        if let Some(t) = flow.last.take().and_then(|l| self.text_mut(l)) {
            t.pop();
        }
        (flow.space, flow.word) = (true, false);
    }
    /// Spaces and line breaks in HTML mostly mean nothing. From here on every sign in a text is one that is seen.
    fn settle(&mut self, id: Id, mut how: How, flow: &mut Flow, pace: &mut Pace) -> Option<()> {
        let name = self.name(id).to_string();
        if let Some(s) = self.attr(id, "style").filter(|s| s.contains("white-space") || s.contains("text-transform")) {
            let mut all = decls(s);
            all.iter().for_each(|d| how.hear(&d.0, &d.1));
            // It is written that way from now on.
            all.retain(|d| d.0 != "text-transform");
            self.set_style(id, &all);
        } else if name == "pre" {
            how.white = White::Pre;
        }
        let kids = std::mem::take(&mut self.nodes[id].kids);
        if let Some(t) = kids.first().filter(|_| name == "pre").and_then(|k| self.text_mut(*k)) {
            let from = if t.starts_with("\r\n") { 2 } else { usize::from(t.starts_with(['\n', '\r'])) };
            t.drain(..from);
        }
        let mut out = Vec::with_capacity(kids.len());
        for k in kids {
            pace.step(self)?;
            if self.text(k).is_some() {
                self.settle_text(k, how, flow, &mut out);
                continue;
            }
            let (block, br) = (self.is_block(k), self.name(k) == "br");
            if block || br {
                self.end(flow);
            }
            if self.name(k) == "img" {
                *flow = Flow { space: false, last: None, word: false };
            }
            if let Some(n) = self.attr(k, "style").filter(|s| s.contains("mso-tab-count")).and_then(|s| decls(s).iter().find(|d| d.0 == "mso-tab-count")?.1.parse::<usize>().ok()) {
                self.nodes[k].up = NOWHERE;
                let t = self.new_node(What::Text("\t".repeat(n.clamp(1, 50))));
                *flow = Flow { space: false, last: None, word: false };
                out.push(t);
                continue;
            }
            self.settle(k, how, flow, pace)?;
            if block {
                self.end(flow);
            }
            out.push(k);
        }
        self.put(out, id, 0);
        Some(())
    }
    /// One text becomes several with breaks between them where its lines count.
    fn settle_text(&mut self, id: Id, how: How, flow: &mut Flow, out: &mut Vec<Id>) {
        out.push(id);
        let raw = std::mem::take(self.text_mut(id).unwrap());
        let (mut on, mut t) = (id, String::with_capacity(raw.len()));
        let mut all = raw.chars().peekable();
        while let Some(c) = all.next() {
            if c == '\r' && all.peek() == Some(&'\n') {
                continue;
            }
            match c {
                '\n' | '\r' if how.white != White::Normal => {
                    *self.text_mut(on).unwrap() = std::mem::take(&mut t);
                    if how.white == White::Line {
                        self.end(flow);
                    }
                    let br = self.new_node(tag("br"));
                    on = self.new_node(What::Text(String::new()));
                    out.extend([br, on]);
                    *flow = Flow { space: how.white == White::Line, last: None, word: false };
                }
                ' ' | '\t' | '\n' | '\r' | '\u{c}' if how.white != White::Pre => {
                    flow.word = false;
                    if !flow.space {
                        t.push(' ');
                        (flow.space, flow.last) = (true, Some(on));
                    }
                }
                '\t' => {
                    t.push('\t');
                    *flow = Flow { space: false, last: None, word: false };
                }
                // The last one stands for a picture, and there is none.
                c if c.is_control() || matches!(c, '\u{feff}' | '\u{fffc}') => {}
                c => {
                    how.write(c, flow.word, &mut t);
                    *flow = Flow { space: false, last: None, word: c.is_alphanumeric() || flow.word && matches!(c, '\'' | '’') };
                }
            }
        }
        *self.text_mut(on).unwrap() = t;
    }
    /// Take away the texts with nothing in them.
    pub(crate) fn empty(&mut self) {
        for id in 0..self.nodes.len() {
            let kids = std::mem::take(&mut self.nodes[id].kids);
            let (gone, kids): (Vec<Id>, Vec<Id>) = kids.into_iter().partition(|k| self.text(*k) == Some(""));
            for k in gone {
                self.nodes[k].up = NOWHERE;
            }
            self.nodes[id].kids = kids;
        }
    }
}
/// A page while it is written. `space`: whether one more space here would not be seen, because of the one before or because a line
/// begins. `last`: a space that would not be seen if the line ended here.
struct Writing<'a> {
    out: String,
    space: bool,
    last: Option<usize>,
    src: &'a dyn Fn(&str) -> Option<String>,
}
impl Writing<'_> {
    /// A line ends or begins.
    fn edge(&mut self) {
        if let Some(at) = self.last.take() {
            self.out.replace_range(at..at + 1, "&nbsp;");
        }
        self.space = true;
    }
}
/// How much may still be read.
struct Pace {
    most: usize,
    /// What has been looked at without becoming a part of the tree counts as well.
    spent: usize,
    until: Instant,
    sheets: usize,
}
impl Pace {
    fn step(&mut self, t: &Tree) -> Option<()> {
        self.spent += 1;
        if self.spent.is_multiple_of(256) && Instant::now() > self.until {
            return None;
        }
        // Every piece is looked at four times at most, and a line of a text is two.
        (self.spent <= self.most * 5 && t.nodes.len() <= self.most * 3).then_some(())
    }
    /// All tags are read.
    fn fits(&mut self, t: &Tree) -> Option<()> {
        (t.nodes.len().max(self.spent) <= self.most).then(|| self.spent = 0)
    }
}
#[derive(Clone, Copy, PartialEq)]
enum White {
    Normal,
    Pre,
    /// Only the line breaks count.
    Line,
}
#[derive(Clone, Copy, PartialEq)]
enum Case {
    AsIs,
    Upper,
    Lower,
    Words,
}
/// What a text takes over that decides which signs are seen.
#[derive(Clone, Copy)]
struct How {
    white: White,
    case: Case,
}
impl How {
    fn hear(&mut self, key: &str, value: &str) {
        let v = value.to_ascii_lowercase();
        match key {
            "white-space" | "white-space-collapse" => {
                self.white = match v.split(' ').next().unwrap_or("") {
                    "pre-line" | "preserve-breaks" => White::Line,
                    "pre" | "pre-wrap" | "break-spaces" | "preserve" => White::Pre,
                    "inherit" => self.white,
                    _ => White::Normal,
                }
            }
            "text-transform" => {
                self.case = match v.as_str() {
                    "uppercase" => Case::Upper,
                    "lowercase" => Case::Lower,
                    "capitalize" => Case::Words,
                    "inherit" => self.case,
                    _ => Case::AsIs,
                }
            }
            _ => {}
        }
    }
    fn write(self, c: char, in_word: bool, out: &mut String) {
        match self.case {
            Case::Upper => out.extend(c.to_uppercase()),
            Case::Words if !in_word => out.extend(c.to_uppercase()),
            Case::Lower => out.extend(c.to_lowercase()),
            _ => out.push(c),
        }
    }
}
/// What came before in the line: whether a space here would not be seen, the text that has the last one, and whether a word goes on.
#[derive(Clone, Copy)]
struct Flow {
    space: bool,
    last: Option<Id>,
    word: bool,
}
/// Whether nobody saw it where it was copied.
fn unseen(says: &[(String, String)]) -> bool {
    let is = |k: &str| says.iter().find(|d| d.0 == k).map(|d| d.1.to_ascii_lowercase()).unwrap_or_default();
    let none = |v: String| matches!(v.as_str(), "0" | "0px" | "0pt" | "0.0pt" | "0.0");
    is("display") == "none"
        || matches!(is("visibility").as_str(), "hidden" | "collapse")
        || is("mso-hide") == "all"
        || none(is("opacity"))
        || is("overflow").starts_with("hidden") && (none(is("max-height")) || none(is("height")) || none(is("width")))
        || is("position") == "absolute"
            && is("clip").replace([' ', ','], "").trim_start_matches("rect(").trim_end_matches(')').replace("px", "").bytes().all(|b| matches!(b, b'0' | b'1'))
            && !is("clip").is_empty()
}
/// Whether another program may be given that.
fn allowed(key: &str, value: &str) -> bool {
    if key == "mso-number-format" {
        // For spreadsheets, with strange signs of its own.
        return true;
    }
    let v: String = value.chars().filter(|c| !c.is_control()).collect::<String>().to_ascii_lowercase();
    let http = |at: usize| ["http://", "https://"].iter().any(|h| v[at..].trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '(' | '"' | '\'')).starts_with(h));
    !["mso-list", "mso-element", "mso-bookmark", "mso-style", "mso-hide"].iter().any(|k| key.starts_with(k))
        && !matches!(key, "behavior" | "-moz-binding" | "position" | "page" | "tab-interval" | "tab-stops")
        && !["\\", "/*", "expression(", "image(", "image-set(", "src("].iter().any(|b| v.contains(b))
        && v.match_indices("url(").all(|(at, _)| http(at + 3))
}
/// The parts of `font: italic bold 12pt/1.2 Arial, sans-serif`. `None`: it names one of the typefaces of Windows, and no size.
pub struct Font {
    pub style: String,
    pub weight: String,
    pub size: String,
    pub family: String,
}
pub fn font(v: &str) -> Option<Font> {
    let (mut style, mut weight, mut left) = ("normal".to_string(), "normal".to_string(), v.trim());
    loop {
        let (word, rest) = left.split_once(' ')?;
        let low = word.to_ascii_lowercase();
        let size = low.split('/').next().unwrap_or("");
        if size.starts_with(|c: char| c.is_ascii_digit() || c == '.') && size.parse::<f32>().is_err()
            || size.contains("small") && size != "small-caps"
            || matches!(size, "medium" | "large" | "larger" | "x-large" | "xx-large" | "xxx-large")
        {
            // `12pt / 1.2 Arial`
            let rest = rest.trim_start();
            let rest = rest.strip_prefix('/').and_then(|r| r.trim_start().split_once(' ')).map_or(rest, |r| r.1);
            return Some(Font { style, weight, size: size.into(), family: rest.trim().into() });
        }
        match low.as_str() {
            "italic" | "oblique" => style = low,
            "bold" | "bolder" | "lighter" => weight = low,
            _ if low.parse::<f32>().is_ok() => weight = low,
            _ => {}
        }
        left = rest.trim_start();
    }
}
/// What a text inside takes over.
pub fn passed_on(all: &[(String, String)]) -> Vec<(String, String)> {
    all.iter().filter(|d| among(PASSED_ON, &d.0)).cloned().collect()
}
/// What a tag means, said as a style.
pub fn of_tag(name: &str) -> Vec<(String, String)> {
    let d = |k: &str, v: &str| vec![(k.to_string(), v.to_string())];
    match name {
        "b" | "strong" | "th" => d("font-weight", "bold"),
        "i" | "em" => d("font-style", "italic"),
        "u" => d("text-decoration", "underline"),
        "s" | "strike" | "del" => d("text-decoration", "line-through"),
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let size = ["24pt", "18pt", "13.5pt", "12pt", "10pt", "8pt"][(name.as_bytes()[1] - b'1') as usize];
            vec![("font-weight".into(), "bold".into()), ("font-size".into(), size.into())]
        }
        _ => vec![],
    }
}

/// Where the end of `name` begins.
fn find_end(s: &str, name: &str) -> usize {
    s.match_indices("</").map(|m| m.0).find(|at| s.as_bytes().get(at + 2..at + 2 + name.len()).is_some_and(|n| n.eq_ignore_ascii_case(name.as_bytes()))).unwrap_or(s.len())
}
/// The tag at the beginning of `s`: its name, what it says, whether it closes itself, and what comes after it.
fn one_tag(s: &str) -> (String, Vec<(String, String)>, bool, &str) {
    let blank = |c: char| c.is_ascii_whitespace();
    let mut rest = &s[1..];
    let to = rest.find(|c: char| blank(c) || matches!(c, '>' | '/')).unwrap_or(rest.len());
    let mut name = rest[..to].to_ascii_lowercase();
    if name == "image" {
        // Every browser takes it for that.
        name = "img".into();
    }
    rest = &rest[to..];
    let (mut attrs, mut closed) = (Vec::<(String, String)>::new(), false);
    loop {
        rest = rest.trim_start_matches(blank);
        match rest.chars().next() {
            None => return (name, attrs, closed, rest),
            Some('>') => return (name, attrs, closed, &rest[1..]),
            Some('/') => {
                closed = true;
                rest = &rest[1..];
                continue;
            }
            _ => closed = false,
        }
        let to = rest.char_indices().skip(1).find(|(_, c)| blank(*c) || matches!(c, '=' | '>' | '/')).map_or(rest.len(), |c| c.0);
        let key = &rest[..to];
        rest = rest[to..].trim_start_matches(blank);
        let mut value = "";
        if let Some(r) = rest.strip_prefix('=') {
            let r = r.trim_start_matches(blank);
            let quote = r.chars().next().filter(|c| matches!(c, '"' | '\''));
            let r = if quote.is_some() { &r[1..] } else { r };
            let to = r.find(|c: char| quote.map_or(blank(c) || c == '>', |q| c == q)).unwrap_or(r.len());
            value = &r[..to];
            rest = &r[to..];
            rest = quote.and_then(|q| rest.strip_prefix(q)).unwrap_or(rest);
        }
        // Those nobody asks for are not even kept until they are thrown away.
        if key.len() > 12 {
            continue;
        }
        let key = key.to_ascii_lowercase();
        if (among(KEPT, &key) || matches!(key.as_str(), "class" | "hidden")) && !attrs.iter().any(|a| a.0 == key) {
            attrs.push((key, plain(value)));
        }
    }
}
/// A text without the names some signs have in it.
fn plain(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut s = raw;
    while let Some(at) = s.find('&') {
        out.push_str(&s[..at]);
        s = &s[at..];
        let end = s.bytes().skip(1).take(32).position(|c| !c.is_ascii_alphanumeric() && c != b'#').map(|n| n + 1);
        let found = end.filter(|e| s.as_bytes()[*e] == b';').and_then(|e| match s[1..e].strip_prefix('#') {
            Some(n) => match n.strip_prefix(['x', 'X']) {
                Some(h) => u32::from_str_radix(h, 16).ok(),
                None => n.parse().ok(),
            }
            .and_then(numbered),
            None => named(&s[1..e]),
        });
        match found {
            Some(c) => {
                out.push(c);
                s = &s[end.unwrap() + 1..];
            }
            None => {
                out.push('&');
                s = &s[1..];
            }
        }
    }
    out + s
}

/// `color: red; font-size: 11pt` in its parts.
pub fn decls(s: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let (mut from, mut quote, mut deep) = (0, None, 0);
    let mut one = |d: &str| {
        if let Some((k, v)) = d.split_once(':').filter(|d| d.1.len() < 2000) {
            let k = k.trim().to_ascii_lowercase();
            let v = v.trim().trim_end_matches("!important").trim();
            if !k.is_empty() && !v.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                out.push((k, v.split_whitespace().collect::<Vec<_>>().join(" ")));
            }
        }
        out.len() < SAYS
    };
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => deep += 1,
            (None, ')') => deep -= 1,
            (None, ';') if deep <= 0 => {
                if !one(&s[from..i]) {
                    return merged(out);
                }
                from = i + 1;
            }
            _ => {}
        }
    }
    one(&s[from..]);
    merged(out)
}
/// What is said last counts, and stands where it was said.
fn merged(mut all: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut seen = HashSet::new();
    let keep: Vec<bool> = all.iter().rev().map(|d| seen.insert(d.0.as_str())).collect();
    let mut keep = keep.into_iter().rev();
    all.retain(|_| keep.next().unwrap());
    all
}
pub fn css(all: &[(String, String)]) -> String {
    all.iter().map(|(k, v)| format!("{k}:{v}")).collect::<Vec<_>>().join(";")
}

/// `p.MsoNormal { … }`: what is for all of a kind, of a class, or both, with the place where it was said.
type Rules = HashMap<(String, String), Vec<(usize, String, String)>>;
fn rules(sheet: &str) -> Rules {
    let mut s = String::with_capacity(sheet.len());
    let mut left = sheet;
    while let Some(at) = left.find("/*") {
        s.push_str(&left[..at]);
        left = left[at..].find("*/").map_or("", |e| &left[at + e + 2..]);
    }
    let s = (s + left).replace("<!--", " ").replace("-->", " ");
    let (mut out, mut n, mut left) = (Rules::new(), 0, s.as_str());
    while let Some(at) = left.find('{') {
        let who = left[..at].rsplit(['}', ';']).next().unwrap_or("").trim().to_ascii_lowercase();
        left = &left[at + 1..];
        if who.starts_with("@media") {
            // For paper, or for a screen of another size.
            let mut deep = 1;
            let end = left.char_indices().find(|(_, c)| {
                deep += match c {
                    '{' => 1,
                    '}' => -1,
                    _ => 0,
                };
                deep == 0
            });
            left = end.map_or("", |e| &left[e.0 + 1..]);
            continue;
        }
        let end = left.find('}').unwrap_or(left.len());
        let body = &left[..end];
        left = left.get(end + 1..).unwrap_or("");
        if who.starts_with('@') {
            continue;
        }
        let mut says = decls(body);
        says.retain(|d| (!d.0.starts_with("mso-") || matches!(d.0.as_str(), "mso-number-format" | "mso-hide" | "mso-tab-count")) && !d.0.starts_with("page"));
        if says.is_empty() {
            continue;
        }
        for w in who.split(',').map(str::trim) {
            let w = w.strip_suffix(":link").unwrap_or(w);
            let (tag, class) = w.split_once('.').map_or((w, None), |(t, c)| (t, Some(c)));
            let good = |n: &str| n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
            if w.is_empty() || !good(tag) || !class.is_none_or(|c| good(c) && !c.is_empty()) {
                continue;
            }
            n += 1;
            if n > RULES {
                return out;
            }
            let all = out.entry((tag.into(), class.unwrap_or("").into())).or_default();
            all.retain(|r| !says.iter().any(|d| d.0 == r.1));
            all.extend(says.iter().take(SAYS * 2 - all.len().min(SAYS * 2)).map(|d| (n, d.0.clone(), d.1.clone())));
        }
    }
    out
}

/// What is on the clipboard as `HTML Format`: the page in it.
pub fn from_clip(b: &[u8]) -> Option<String> {
    let b = &b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())];
    let head = String::from_utf8_lossy(&b[..b.iter().position(|c| *c == b'<').unwrap_or(b.len().min(400))]).into_owned();
    let at = |k: &str| head.lines().find_map(|l| l.trim().strip_prefix(k)?.trim().parse::<usize>().ok());
    let part = |a: &str, z: &str| at(a).zip(at(z)).filter(|(a, z)| *a > 0 && a < z).and_then(|(a, z)| b.get(a..z.min(b.len())));
    let page = part("StartHTML:", "EndHTML:").or_else(|| part("StartFragment:", "EndFragment:"))?;
    Some(String::from_utf8_lossy(page).into_owned())
}
/// The other way round.
pub fn to_clip(html: &str) -> Vec<u8> {
    let head = |a: usize, b: usize, c: usize, d: usize| format!("Version:0.9\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n");
    const BEFORE: &str = "<html><head><meta charset=\"utf-8\"></head><body><!--StartFragment-->";
    const AFTER: &str = "<!--EndFragment--></body></html>";
    let a = head(0, 0, 0, 0).len();
    let c = a + BEFORE.len();
    let d = c + html.len();
    let mut out = (head(a, d + AFTER.len(), c, d) + BEFORE + html + AFTER).into_bytes();
    out.push(0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn again(html: &str) -> String {
        Tree::read(html).unwrap().html()
    }
    #[test]
    fn what_is_seen_stays_and_the_rest_goes() {
        for (html, want) in [
            ("<p>One\r\n  two &amp; three&nbsp;</p>\n\n<p>x</p>", "<p>One two &amp; three&nbsp;</p><p>x</p>"),
            ("a<script>alert(1)</script><b onclick=x>b</b>", "a<b>b</b>"),
            ("<a href=\"java\nscript:x\">a</a><a href='mailto:a@b.c'>b</a>", "a<a href=\"mailto:a@b.c\">b</a>"),
            ("<p>a<p>b<div>c</div>", "<p>a</p><p>b</p><div>c</div>"),
            ("<!--[if gte vml 1]><v:shape>x</v:shape><![endif]--><![if !vml]><img src=a.png v:shapes=b><![endif]>", "<img src=\"a.png\">"),
            ("<span>a<o:p></o:p></span><o:p>&nbsp;</o:p>", "<span>a</span>&nbsp;"),
            ("a < b & c &lt;d&gt; &#8364;&#x41; &nope; &copy;", "a &lt; b &amp; c &lt;d&gt; €A &amp;nope; ©"),
            ("<pre>a\n  b\n</pre>", "<pre>a<br>&nbsp; b<br></pre>"),
            ("<b> a </b> <i> b </i>", "<b>a </b><i>b</i>"),
        ] {
            assert_eq!(again(html), want, "{html}");
            assert_eq!(again(&again(html)), again(want), "{html}");
        }
        assert!(Tree::read(&"<b>".repeat(300_000)).is_none());
        // Nobody nests like that, but it is read.
        let deep = format!("{}x{}", "<span>".repeat(3000), "</span>".repeat(3000));
        assert!(again(&deep).contains('x'));
    }
    #[test]
    fn signs_come_as_names_numbers_and_letters_of_pictures() {
        for (html, want) in [
            ("M&uuml;ller, caf&eacute;, &szlig; &Aring; &iquest;qu&eacute;? &amp;uuml;", "Müller, café, ß Å ¿qué? &amp;uuml;"),
            ("it&#146;s &#147;ok&#148; &#150; &#x85; &#xD800; &#0;", "it’s “ok” – … &amp;#xD800;"),
            ("<p title='&eacute;&nope'>a</p>", "<p title=\"é&amp;nope\">a</p>"),
            ("<span style='font-family:Wingdings'>J</span> <span style='font-family:Wingdings;color:red'>( \u{e0}</span>", "<span>☺</span> <span style=\"color:red\">☎ →</span>"),
            ("<font face=Symbol size=2>a \u{b7}</font>", "<font size=\"2\">α •</font>"),
            ("<b style='font:bold 9pt Wingdings'>n</b>", "<b style=\"font-style:normal;font-weight:bold;font-size:9pt\">■</b>"),
            // A typeface inside counts for itself, and where there is no such sign the letter keeps the one it has.
            ("<span style='font-family:Symbol'>\u{b7}<span style='font-family:Arial'>a</span></span>", "<span>•<span style=\"font-family:Arial\">a</span></span>"),
            ("<span style='font-family:Wingdings'>$</span>", "<span style=\"font-family:Wingdings\">$</span>"),
            ("<span style='font-family:Wingdings'>J$J</span>", "<span>☺<span style=\"font-family:Wingdings\">$</span>☺</span>"),
        ] {
            assert_eq!(again(html), want, "{html}");
            assert_eq!(again(want), want, "{html}");
        }
    }
    #[test]
    fn what_nobody_saw_is_not_shown() {
        for hidden in [
            "style='display:none'",
            "style='Visibility: hidden'",
            "hidden",
            "style='mso-hide:all'",
            "class=pre",
            "style='max-height:0px;overflow:hidden'",
            "style='position:absolute;clip:rect(0, 0, 0, 0)'",
        ] {
            let html = format!("<style>.pre {{display:none}}</style><div {hidden}>Nobody <b>sees</b> it</div><p>Hello</p>");
            assert_eq!(again(&html), "<p>Hello</p>", "{hidden}");
        }
        assert_eq!(again("<div style='display:block;overflow:hidden'>a</div>"), "<div style=\"display:block;overflow:hidden\">a</div>");
    }
    #[test]
    fn nothing_leads_to_a_place_it_should_not() {
        for (html, want) in [
            ("a<image src='https://a.b/c.png'>", "a<img src=\"https://a.b/c.png\">"),
            ("a<b src='file://server/x'>b</b><frame src='file://server/x'><bgsound src=x><layer src=x>", "a<b>b</b>"),
            ("<p style='background:u\\72l(file://server/x.png);color:red'>a</p>", "<p style=\"color:red\">a</p>"),
            ("<p style='background:ur/**/l(x)'>a</p>", "<p>a</p>"),
            ("<p style='background:url(http://a/b),url(file://server/x.png)'>a</p>", "<p>a</p>"),
            ("<p style='background:url( \"https://a/b\")'>a</p>", "<p style=\"background:url( &quot;https://a/b&quot;)\">a</p>"),
            ("<p style='background:image-set(\"file://s/x\" 1x)'>a</p>", "<p>a</p>"),
            ("<b<script>x</b<script>", "x"),
            ("<td style='mso-number-format:\"\\#\\,0\"'>1</td>", "<td style=\"mso-number-format:&quot;\\#\\,0&quot;\">1</td>"),
        ] {
            assert_eq!(again(html), want, "{html}");
        }
    }
    #[test]
    fn spaces_tabs_and_lines_are_kept_where_they_count() {
        for (html, want) in [
            ("<pre>\ncode\n\n</pre>", "<pre>code<br><br></pre>"),
            ("<p style='white-space:pre-line'>a   b \n c</p>", "<p style=\"white-space:pre-line\">a b<br>c</p>"),
            ("<pre>a <span style='white-space:nowrap'>b\n c</span></pre>", "<pre>a <span style=\"white-space:nowrap\">b c</span></pre>"),
            ("<table> <tr>\n<td>a</td> </tr>\n</table>", "<table><tr><td>a</td></tr></table>"),
            ("<p>a<span style='mso-tab-count:2'>&nbsp; &nbsp; </span>b</p>", &format!("<p>a{0}{0}b</p>", "<span style=\"mso-tab-count:1\">&nbsp;&nbsp;&nbsp;&nbsp;</span>")),
            ("<pre>\ta</pre>", "<pre><span style=\"mso-tab-count:1\">&nbsp;&nbsp;&nbsp;&nbsp;</span>a</pre>"),
            ("<p style='text-transform:uppercase'>nora <i>ß</i> <b style='text-transform:none'>lind</b></p>", "<p>NORA <i>SS</i> <b>lind</b></p>"),
            ("<p style='text-transform:capitalize'>it's n<b>or</b>a's &eacute;t&eacute;</p>", "<p>It's N<b>or</b>a's Été</p>"),
            ("<body dir=RTL><p>a</p></body>", "<div dir=\"RTL\"><p>a</p></div>"),
            ("<html><head><title>x</title><body><p>a</p>", "<p>a</p>"),
        ] {
            assert_eq!(again(html), want, "{html}");
            assert_eq!(again(&again(html)), again(html), "{html}");
        }
        // A space at the end of a line was written by somebody.
        let mut t = Tree::read("<p><b>a</b></p><p>c</p>").unwrap();
        let b = t.all().into_iter().find(|i| t.text(*i) == Some("a")).unwrap();
        t.text_mut(b).unwrap().push_str(" b ");
        assert_eq!((t.html().as_str(), again(&t.html())), ("<p><b>a b&nbsp;</b></p><p>c</p>", t.html()));
    }
    /// Each of these took minutes, or the thread with it.
    #[test]
    fn no_page_is_too_strange_or_too_slow() {
        for html in
            ["a</é", "<p>x</p></ż", "a</p ł", "<", "</", "</>", "<é>", "<a href=", "<p style=\"", "<!--", "<style>/*/", "<style", "<table><tr><td>", "a&#xD800;b&é;", "&", "&#;", "&#x;", "<b a=\"é"]
        {
            let _ = Tree::read(html).map(|t| again(&t.html()));
        }
        let many = |n: usize, s: &str| s.repeat(n);
        let since = Instant::now();
        for (html, read) in [
            ("x".to_string() + &many(300_000, "<title></title>"), false),
            ("x".to_string() + &many(300_000, "<style></style>"), false),
            (many(400_000, "<!---->"), false),
            (many(40_000, "</b>") + "x", true),
            (format!("<b {}>x</b>", (0..50_000).map(|i| format!("a{i} ")).collect::<String>()), true),
            (format!("<b style='{}'>x</b>", (0..50_000).map(|i| format!("a{i}:1;")).collect::<String>()), true),
            (format!("<style>{}</style>{}", (0..20_000).map(|i| format!("b.a{}{{c{i}:red;d:9pt}}", i % 9)).collect::<String>(), many(1000, "<b class='a1 a2 a3'>x</b>")), true),
            (many(8000, "<b style=font-family:symbol>a</b>"), true),
            (many(25_000, "<a>x</a>"), true),
            (format!("<pre>{}</pre>", many(20_000, "a\n")), true),
        ] {
            let t = Instant::now();
            assert_eq!(Tree::read(&html).is_some(), read, "{}", &html[..40]);
            assert!(t.elapsed() < LONGEST * 2, "{} {:?}", &html[..40], t.elapsed());
        }
        assert!(since.elapsed() < Duration::from_secs(20), "{:?}", since.elapsed());
    }
    #[test]
    fn a_style_sheet_goes_where_it_applies() {
        let html = "<html><head><style><!-- /* Style Definitions */ @font-face {font-family:Aptos;}\n p.MsoNormal, li.MsoNormal\n\t{mso-style-parent:\"\"; margin:0in; font-size:11.0pt; font-family:\"Aptos\",sans-serif;}\n a:link, span.MsoHyperlink {color:#0563C1; text-decoration:underline;}\n @page WordSection1 {size:8.5in 11.0in;}\n--></style></head><body lang=EN-US link=blue style='tab-interval:.5in'><!--StartFragment--><p class=MsoNormal style='font-size:14.0pt;mso-list:l0 level1'>Hi <a href=\"https://a.b\">x</a></p><!--EndFragment--></body></html>";
        assert_eq!(
            again(html),
            "<p style=\"margin:0in;font-family:&quot;Aptos&quot;,sans-serif;font-size:14.0pt\">Hi <a href=\"https://a.b\" style=\"color:#0563C1;text-decoration:underline\">x</a></p>"
        );
    }
    #[test]
    fn only_what_was_copied_and_how_it_looked_there() {
        let inside = "<html><body><p style='color:red;margin:0'><b><!--StartFragment-->one <i>two</i><!--EndFragment--></b> three</p></body></html>";
        assert_eq!(again(inside), "<span style=\"font-weight:bold;color:red\">one <i>two</i></span>");
        // Cells are nothing without their table.
        let cells = "<html><body><table><!--StartFragment--><tr><td>1</td><td>2</td></tr><!--EndFragment--></table></body></html>";
        assert_eq!(again(cells), "<table><tr><td>1</td><td>2</td></tr></table>");
    }
    #[test]
    fn the_clipboard_says_where_the_page_is() {
        let html = "<p>zażółć 😀</p>";
        let b = to_clip(html);
        let t = String::from_utf8(b.clone()).unwrap();
        let at = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)).unwrap().parse::<usize>().unwrap();
        assert_eq!(&t.as_bytes()[at("StartFragment:")..at("EndFragment:")], html.as_bytes());
        assert_eq!(again(&from_clip(&b).unwrap()), html);
        let old = "Version:0.9\r\nStartHTML:-1\r\nEndHTML:-1\r\nStartFragment:0000000081\r\nEndFragment:0000000089\r\n<b>x</b>";
        assert!(from_clip(old.as_bytes()).is_some());
        for bad in ["", "StartHTML:5", "StartHTML:900\r\nEndHTML:950\r\n<b>", "nothing"] {
            assert_eq!(from_clip(bad.as_bytes()), None, "{bad}");
        }
    }
}
