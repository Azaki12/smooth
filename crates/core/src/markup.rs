//! What other programs put on the clipboard as HTML, as a tree: without anything that runs or that only its own program understands,
//! and with the rules of its style sheet written where they apply, so that every piece of it looks the same anywhere.
use std::collections::HashMap;

pub type Id = usize;
/// Of something that is not in the tree any more.
pub const NOWHERE: Id = usize::MAX;
/// Deeper than that nobody nests anything on purpose.
const DEEP: usize = 90;
/// More pieces than that are a whole book.
const MOST: usize = 60_000;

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
}
/// The first node holds all the others.
#[derive(Clone, Debug)]
pub struct Tree {
    pub nodes: Vec<Node>,
}
impl Default for Tree {
    fn default() -> Self {
        Tree { nodes: vec![Node { up: NOWHERE, kids: vec![], what: tag("") }] }
    }
}
pub fn tag(name: &str) -> What {
    What::Tag { name: name.into(), attrs: vec![] }
}

const BLOCKS: &str = " p div h1 h2 h3 h4 h5 h6 ul ol li table tbody thead tfoot tr td th blockquote pre hr dl dt dd center section article header footer aside nav main address form fieldset figure figcaption caption details summary html body ";
const VOID: &str = " br img hr col wbr area input embed source track base meta link param ";
/// These go, and everything in them.
const GONE: &str = " script style title head meta link base xml object iframe template noscript svg math canvas video audio input select textarea button embed param source track area map wbr ";
const KEPT: &str = " style href src width height alt title border cellpadding cellspacing align valign bgcolor color face size colspan rowspan dir lang type start value nowrap ";
/// What a text takes over from whatever it is in.
const PASSED_ON: &str = " color font-family font-size font-weight font-style text-decoration text-decoration-line background background-color font ";
fn among(list: &str, name: &str) -> bool {
    !name.is_empty() && !name.contains(' ') && list.contains(&format!(" {name} "))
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
    pub fn index(&self, id: Id) -> usize {
        self.nodes.get(self.nodes[id].up).and_then(|p| p.kids.iter().position(|k| *k == id)).unwrap_or(0)
    }
    pub fn new_node(&mut self, what: What) -> Id {
        self.nodes.push(Node { up: NOWHERE, kids: vec![], what });
        self.nodes.len() - 1
    }
    pub fn place(&mut self, id: Id, up: Id, at: usize) {
        self.cut(id);
        let at = at.min(self.nodes[up].kids.len());
        self.nodes[up].kids.insert(at, id);
        self.nodes[id].up = up;
    }
    pub fn last(&mut self, id: Id, up: Id) {
        self.place(id, up, usize::MAX);
    }
    pub fn before(&mut self, id: Id, other: Id) {
        self.cut(id);
        self.place(id, self.nodes[other].up, self.index(other));
    }
    pub fn after(&mut self, id: Id, other: Id) {
        self.cut(id);
        self.place(id, self.nodes[other].up, self.index(other) + 1);
    }
    pub fn cut(&mut self, id: Id) {
        let up = std::mem::replace(&mut self.nodes[id].up, NOWHERE);
        if let Some(p) = self.nodes.get_mut(up) {
            p.kids.retain(|k| *k != id);
        }
    }
    /// Only what is in it stays.
    pub fn unwrap(&mut self, id: Id) {
        for k in self.nodes[id].kids.clone() {
            self.before(k, id);
        }
        self.cut(id);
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
        for k in &from.nodes[id].kids {
            let k = self.graft(from, *k);
            self.nodes[k].up = new;
            self.nodes[new].kids.push(k);
        }
        new
    }

    pub fn html(&self) -> String {
        let (mut out, mut space) = (String::new(), true);
        self.nodes[0].kids.iter().for_each(|k| self.write(*k, &mut out, &mut space));
        out
    }
    /// `space`: whether one more space here would not be seen, because of the one before or because a line begins.
    fn write(&self, id: Id, out: &mut String, space: &mut bool) {
        match &self.nodes[id].what {
            What::Text(t) => {
                for c in t.chars() {
                    match c {
                        '&' => out.push_str("&amp;"),
                        '<' => out.push_str("&lt;"),
                        '>' => out.push_str("&gt;"),
                        '\u{a0}' => out.push_str("&nbsp;"),
                        ' ' if *space => out.push_str("&nbsp;"),
                        c => out.push(c),
                    }
                    *space = c == ' ' && !*space;
                }
            }
            What::Tag { name, attrs } => {
                let block = blocks(name);
                *space |= block;
                out.push('<');
                out.push_str(name);
                for (k, v) in attrs {
                    *out += &format!(" {k}=\"{}\"", v.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;"));
                }
                out.push('>');
                if !among(VOID, name) {
                    self.nodes[id].kids.iter().for_each(|k| self.write(*k, out, space));
                    *out += &format!("</{name}>");
                }
                match name.as_str() {
                    "img" => *space = false,
                    _ => *space |= block || name == "br",
                }
            }
        }
    }

    /// `None` if there is more of it than anybody wants to keep.
    pub fn read(html: &str) -> Option<Tree> {
        let mut t = Tree::default();
        let css = t.grow(html)?;
        t.dress(&rules(&css));
        t.only_copied();
        t.sift();
        t.settle(0, false, &mut (true, None));
        for i in t.all() {
            if t.text(i) == Some("") {
                t.cut(i);
            }
        }
        Some(t)
    }
    /// Read the tags. Gives back the style sheets.
    fn grow(&mut self, html: &str) -> Option<String> {
        let (mut open, mut sheets, mut s) = (vec![0], String::new(), html);
        while !s.is_empty() {
            if self.nodes.len() > MOST {
                return None;
            }
            let on = *open.last().unwrap();
            let Some(at) = s.find('<') else {
                self.say(on, s);
                break;
            };
            if at > 0 {
                self.say(on, &s[..at]);
                s = &s[at..];
            }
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
                let end = s.find('>').unwrap_or(s.len() - 1);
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
                s = &s[end + 1..];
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
                let end = s.to_ascii_lowercase().find(&format!("</{name}")).unwrap_or(s.len());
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
        Some(sheets)
    }
    fn say(&mut self, on: Id, raw: &str) {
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
    fn dress(&mut self, rules: &[Rule]) {
        if rules.is_empty() {
            return;
        }
        let mut by: HashMap<&str, Vec<&Rule>> = HashMap::new();
        for r in rules {
            by.entry(r.class.as_deref().or(r.tag.as_deref()).unwrap_or("")).or_default().push(r);
        }
        for id in self.all() {
            if self.text(id).is_some() || id == 0 {
                continue;
            }
            let name = self.name(id).to_string();
            let class = self.attr(id, "class").unwrap_or("").to_ascii_lowercase();
            let mut mine: Vec<&Rule> = std::iter::once(name.as_str())
                .chain(class.split_whitespace())
                .flat_map(|k| by.get(k).into_iter().flatten())
                .filter(|r| r.tag.as_ref().is_none_or(|t| *t == name) && r.class.as_ref().is_none_or(|c| class.split_whitespace().any(|x| x == c)))
                .copied()
                .collect();
            mine.sort_by_key(|r| (r.class.is_some(), r.tag.is_some(), r.at));
            if mine.is_empty() {
                continue;
            }
            let mut all: Vec<(String, String)> = vec![];
            let own = self.style(id);
            for d in mine.iter().flat_map(|r| &r.says).chain(&own) {
                all.retain(|x| x.0 != d.0);
                all.push(d.clone());
            }
            self.set_style(id, &all);
        }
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
                self.nodes[0].kids.clone().into_iter().for_each(|k| self.cut(k));
                let on = if around.is_empty() {
                    0
                } else {
                    let n = self.new_node(tag(holds));
                    self.set_style(n, &around);
                    self.last(n, 0);
                    n
                };
                kids.into_iter().for_each(|k| self.last(k, on));
            }
        }
    }
    /// Leave out what nobody else understands, what runs, and what leads to places it should not.
    fn sift(&mut self) {
        for id in self.all() {
            if id == 0 || !self.there(id) || self.text(id).is_some() {
                continue;
            }
            let name = self.name(id).to_string();
            if among(GONE, &name) || name.starts_with('!') {
                self.cut(id);
                continue;
            }
            let mut says = self.style(id);
            says.retain(|(k, v)| {
                let mso = k.starts_with("mso-") && (k.starts_with("mso-list") || k.starts_with("mso-element") || k.starts_with("mso-bookmark") || k.starts_with("mso-style"));
                let v = v.to_ascii_lowercase();
                !mso && !matches!(k.as_str(), "behavior" | "-moz-binding" | "position" | "page" | "tab-interval" | "tab-stops")
                    && !v.contains("expression(")
                    && (!v.contains("url(") || v.contains("url(http") || v.contains("url(\"http") || v.contains("url('http"))
            });
            // The signs in front of lists come in typefaces where letters are something else.
            let signs = says.iter().find(|d| d.0 == "font-family").map(|d| d.1.trim_start_matches(['"', '\'']).to_ascii_lowercase()).filter(|f| f.starts_with("symbol") || f.starts_with("wingdings"));
            if signs.is_some() {
                let texts: Vec<Id> = self.all().into_iter().filter(|i| self.text(*i).is_some() && self.ups(*i).any(|u| u == id)).collect();
                for t in texts {
                    if let Some(t) = self.text_mut(t) {
                        *t = t.replace(['\u{b7}', '\u{f0b7}'], "•").replace(['§', '\u{f0a7}'], "▪");
                    }
                }
                says.retain(|d| d.0 != "font-family");
            }
            self.set_style(id, &says);
            if let What::Tag { attrs, .. } = &mut self.nodes[id].what {
                attrs.retain(|(k, v)| {
                    let to: String = v.chars().filter(|c| !c.is_whitespace() && !c.is_control()).take(12).collect::<String>().to_ascii_lowercase();
                    among(KEPT, k) && !(k == "href" && ["javascript:", "vbscript:", "data:"].iter().any(|b| to.starts_with(b)))
                });
            }
            let body = passed_on(&self.style(id));
            if name == "body" && !body.is_empty() {
                self.rename(id, "div");
                self.set_style(id, &body);
            } else if matches!(name.as_str(), "html" | "body") || name.contains(':') || name == "a" && self.attr(id, "href").is_none() {
                self.unwrap(id);
            }
        }
    }
    /// Spaces and line breaks in HTML mostly mean nothing. From here on every sign in a text is one that is seen.
    /// `flow`: whether a space here would not be seen, and the text that has the last one.
    fn settle(&mut self, id: Id, pre: bool, flow: &mut (bool, Option<Id>)) {
        let end = |t: &mut Tree, flow: &mut (bool, Option<Id>)| {
            if let Some(t) = flow.1.take().and_then(|l| t.text_mut(l)) {
                t.pop();
            }
            flow.0 = true;
        };
        if let Some(t) = self.text(id) {
            let t = t.replace("\r\n", "\n").replace('\r', "\n");
            if pre {
                let mut lines = t.split('\n');
                let one = |l: &str| l.replace('\t', "\u{a0}\u{a0}\u{a0}\u{a0}").chars().filter(|c| !c.is_control()).collect::<String>();
                *self.text_mut(id).unwrap() = one(lines.next().unwrap_or(""));
                let mut at = id;
                for l in lines {
                    for what in [tag("br"), What::Text(one(l))] {
                        let n = self.new_node(what);
                        self.after(n, at);
                        at = n;
                    }
                }
                return *flow = (false, None);
            }
            let mut out = String::with_capacity(t.len());
            for c in t.chars() {
                if matches!(c, ' ' | '\t' | '\n' | '\u{c}') {
                    if !flow.0 {
                        out.push(' ');
                        *flow = (true, Some(id));
                    }
                } else if !c.is_control() && c != '\u{feff}' {
                    out.push(c);
                    *flow = (false, None);
                }
            }
            *self.text_mut(id).unwrap() = out;
            return;
        }
        let name = self.name(id).to_string();
        let block = blocks(&name);
        if block || name == "br" {
            end(self, flow);
        }
        if name == "img" {
            *flow = (false, None);
        }
        let own = self.style(id).into_iter().find(|d| d.0 == "white-space").map(|d| d.1.starts_with("pre") || d.1.starts_with("break-spaces"));
        let pre = own.unwrap_or(pre || name == "pre");
        for k in self.nodes[id].kids.clone() {
            self.settle(k, pre, flow);
        }
        if block {
            end(self, flow);
        }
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

/// The tag at the beginning of `s`: its name, what it says, whether it closes itself, and what comes after it.
fn one_tag(s: &str) -> (String, Vec<(String, String)>, bool, &str) {
    let mut rest = &s[1..];
    let to = rest.find(|c: char| c.is_whitespace() || matches!(c, '>' | '/')).unwrap_or(rest.len());
    let name = rest[..to].to_ascii_lowercase();
    rest = &rest[to..];
    let (mut attrs, mut closed) = (Vec::<(String, String)>::new(), false);
    loop {
        rest = rest.trim_start();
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
        let to = rest.char_indices().skip(1).find(|(_, c)| c.is_whitespace() || matches!(c, '=' | '>' | '/')).map_or(rest.len(), |c| c.0);
        let key = rest[..to].to_ascii_lowercase();
        rest = rest[to..].trim_start();
        let mut value = "";
        if let Some(r) = rest.strip_prefix('=') {
            let r = r.trim_start();
            let quote = r.chars().next().filter(|c| matches!(c, '"' | '\''));
            let r = if quote.is_some() { &r[1..] } else { r };
            let to = r.find(|c: char| quote.map_or(c.is_whitespace() || c == '>', |q| c == q)).unwrap_or(r.len());
            value = &r[..to];
            rest = &r[to..];
            rest = quote.and_then(|q| rest.strip_prefix(q)).unwrap_or(rest);
        }
        if !attrs.iter().any(|a| a.0 == key) {
            attrs.push((key, plain(value)));
        }
    }
}
/// A text without the names some signs have in it.
fn plain(raw: &str) -> String {
    const NAMES: [(&str, char); 42] = [
        ("amp", '&'),
        ("lt", '<'),
        ("gt", '>'),
        ("quot", '"'),
        ("apos", '\''),
        ("nbsp", '\u{a0}'),
        ("copy", '©'),
        ("reg", '®'),
        ("trade", '™'),
        ("mdash", '—'),
        ("ndash", '–'),
        ("hellip", '…'),
        ("bull", '•'),
        ("middot", '·'),
        ("laquo", '«'),
        ("raquo", '»'),
        ("lsquo", '‘'),
        ("rsquo", '’'),
        ("sbquo", '‚'),
        ("ldquo", '“'),
        ("rdquo", '”'),
        ("bdquo", '„'),
        ("euro", '€'),
        ("pound", '£'),
        ("yen", '¥'),
        ("cent", '¢'),
        ("sect", '§'),
        ("para", '¶'),
        ("deg", '°'),
        ("plusmn", '±'),
        ("times", '×'),
        ("divide", '÷'),
        ("frac12", '½'),
        ("shy", '\u{ad}'),
        ("ensp", '\u{2002}'),
        ("emsp", '\u{2003}'),
        ("thinsp", '\u{2009}'),
        ("zwnj", '\u{200c}'),
        ("zwj", '\u{200d}'),
        ("rarr", '→'),
        ("larr", '←'),
        ("bullet", '•'),
    ];
    let mut out = String::with_capacity(raw.len());
    let mut s = raw;
    while let Some(at) = s.find('&') {
        out.push_str(&s[..at]);
        s = &s[at..];
        let end = s.char_indices().skip(1).take(12).find(|(_, c)| !c.is_ascii_alphanumeric() && *c != '#').map(|c| c.0);
        let name = &s[1..end.unwrap_or(s.len()).min(s.len())];
        let found = match name.strip_prefix('#') {
            Some(n) => match n.strip_prefix(['x', 'X']) {
                Some(h) => u32::from_str_radix(h, 16).ok(),
                None => n.parse().ok(),
            }
            .and_then(char::from_u32),
            None => NAMES.iter().find(|n| n.0 == name).map(|n| n.1),
        };
        match found.filter(|_| end.is_some_and(|e| s[e..].starts_with(';'))) {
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
        if let Some((k, v)) = d.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            let v = v.trim().trim_end_matches("!important").trim();
            if !k.is_empty() && !v.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                out.retain(|x| x.0 != k);
                out.push((k, v.split_whitespace().collect::<Vec<_>>().join(" ")));
            }
        }
    };
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => deep += 1,
            (None, ')') => deep -= 1,
            (None, ';') if deep <= 0 => {
                one(&s[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    one(&s[from..]);
    out
}
pub fn css(all: &[(String, String)]) -> String {
    all.iter().map(|(k, v)| format!("{k}:{v}")).collect::<Vec<_>>().join(";")
}

/// `p.MsoNormal { … }`: what is for all of a kind, of a class, or both.
struct Rule {
    tag: Option<String>,
    class: Option<String>,
    says: Vec<(String, String)>,
    at: usize,
}
fn rules(sheet: &str) -> Vec<Rule> {
    let mut s = String::with_capacity(sheet.len());
    let mut left = sheet;
    while let Some(at) = left.find("/*") {
        s.push_str(&left[..at]);
        left = left[at..].find("*/").map_or("", |e| &left[at + e + 2..]);
    }
    let s = (s + left).replace("<!--", " ").replace("-->", " ");
    let (mut out, mut left) = (vec![], s.as_str());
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
        let mut says = decls(&left[..end]);
        says.retain(|d| (!d.0.starts_with("mso-") || d.0 == "mso-number-format") && !d.0.starts_with("page"));
        left = left.get(end + 1..).unwrap_or("");
        if who.starts_with('@') || says.is_empty() || out.len() > 3000 {
            continue;
        }
        for w in who.split(',').map(str::trim) {
            let w = w.strip_suffix(":link").unwrap_or(w);
            let (tag, class) = w.split_once('.').map_or((w, None), |(t, c)| (t, Some(c)));
            let good = |n: &str| n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
            if w.is_empty() || !good(tag) || !class.is_none_or(|c| good(c) && !c.is_empty()) {
                continue;
            }
            out.push(Rule { tag: Some(tag.to_string()).filter(|t| !t.is_empty()), class: class.map(String::from), says: says.clone(), at: out.len() });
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
        assert!(Tree::read(&"<b>".repeat(100_000)).is_none());
        // Nobody nests like that, but it is read.
        let deep = format!("{}x{}", "<span>".repeat(3000), "</span>".repeat(3000));
        assert!(again(&deep).contains('x'));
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
