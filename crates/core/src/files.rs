//! Finding files by name: who is asked, what is shown of the answers, and in which order.
use crate::search::folded;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub name: String,
    pub path: String,
    pub folder: bool,
}

/// How many are shown.
pub const MAX: usize = 8;
/// How many Windows is asked for, to choose the best of them. That takes it no longer.
const CHOICE: usize = 32;
/// How many when those were nearly all parts of something bigger. Rarely, as each of them takes a moment.
const MANY: usize = 300;
/// What programs keep for themselves, and shortcuts to apps, which are found as apps.
const OF_NO_USE: [&str; 2] = [r"\AppData\", r"\Start Menu\"];
const BIN: &str = r"\$Recycle.Bin\";
/// Right on a disk: what Windows keeps there for itself, and the one from before an upgrade (or `Windows.old.000`) with the files of everybody.
const OF_THE_DISK: [&str; 4] = ["System Volume Information", "Recovery", "Config.Msi", "Windows.old"];
/// Folders full of parts of something bigger, there by the thousand.
const PARTS: [&str; 4] = ["node_modules", "site-packages", "__pycache__", ".git"];

/// What was typed, without the characters no name can have. To those who are asked they would be commands. What parts a path or an address parts words.
pub fn words(query: &str) -> Vec<String> {
    let odd = |c: char| r#"*?"<>|"#.contains(c) || c.is_control();
    query.split(|c: char| c.is_whitespace() || r"\/:".contains(c)).map(|w| w.replace(odd, "")).filter(|w| !w.is_empty()).collect()
}
/// Whether the index may be asked who has this somewhere inside a word. With a digit in it that takes half a minute, in which nobody else gets an answer. The same goes for the beginning or the whole of a name.
pub fn quick_by_letters(word: &str) -> bool {
    !word.chars().any(char::is_numeric)
}

/// Whether the folders themselves are gone through for that: only for what the index is not asked, and not for a sign or two, which are in every other name.
fn worth_a_walk(words: &[String]) -> bool {
    words.iter().any(|w| !quick_by_letters(w)) && words.iter().map(|w| w.chars().count()).sum::<usize>() > 2
}
/// Whether a name has every one of these words somewhere.
pub struct Wanted(Vec<String>);
impl Wanted {
    pub fn new(words: &[String]) -> Wanted {
        Wanted(words.iter().map(|w| folded(w)).collect())
    }
    pub fn is(&self, name: &str) -> bool {
        // Thousands of names a second come by, and most have no digit.
        let digits = self.0.iter().any(|w| !quick_by_letters(w));
        if digits && quick_by_letters(name) {
            return false;
        }
        let name = folded(name);
        self.0.iter().all(|w| name.contains(w))
    }
}

fn within(path: &str, dir: &str) -> bool {
    path.strip_prefix(dir).is_some_and(|r| r.len() > 1 && r.starts_with('\\'))
}
fn of_use(low: &str) -> bool {
    !OF_NO_USE.iter().any(|p| low.contains(&p.to_lowercase()))
}
/// Whether it is worth showing.
pub fn useful(path: &str) -> bool {
    !path.is_empty() && of_use(&path.to_lowercase())
}

/// Where things are on this computer.
#[derive(Clone, Debug)]
pub struct Places {
    pub home: String,
    /// Folders of the user that are somewhere else, such as the documents on another disk.
    pub known: Vec<String>,
    /// The folder of Windows itself.
    pub windows: String,
    /// The letters of the disks that are built in.
    pub disks: Vec<char>,
}
impl Places {
    pub fn new(home: &str, known: &[String], windows: &str, disks: Vec<char>) -> Places {
        let end = |s: &str| s.trim_end_matches('\\').to_string();
        let mut p = Places { home: end(home), known: vec![], windows: end(windows), disks };
        let (h, w) = (p.home.to_lowercase(), p.windows.to_lowercase());
        for k in known.iter().map(|k| end(k)) {
            let low = k.to_lowercase();
            // One that has everything in it says nothing about whose it is.
            let all = [&h, &w].iter().any(|d| **d == low || within(d, &low));
            let inside = |d: &str| within(&low, &d.to_lowercase());
            if p.sound(&format!("{k}\\x")) && !all && !inside(&p.home) && !p.known.iter().any(|o| o.eq_ignore_ascii_case(&k) || inside(o)) {
                p.known.push(k);
            }
        }
        p
    }
    /// The folder with those of everybody, unless the user's own one is right on the disk.
    fn everybody(&self) -> Option<&str> {
        self.home.rsplit_once('\\').map(|(up, _)| up).filter(|up| up.len() > 2)
    }
    /// That of them which is there for all.
    fn public(&self) -> Option<String> {
        self.everybody().map(|up| format!("{up}\\Public"))
    }
    /// The whole path of something on a built-in disk, and nothing in it that means something else.
    fn sound(&self, path: &str) -> bool {
        let b: Vec<char> = path.chars().take(3).collect();
        let plain = |p: &str| !p.is_empty() && p != "." && p != ".." && !p.chars().any(|c| "/:*?\"<>|".contains(c) || c.is_control());
        b.len() == 3 && b[1..] == [':', '\\'] && self.disks.iter().any(|d| d.eq_ignore_ascii_case(&b[0])) && path[3..].split('\\').all(plain)
    }
    /// What was typed or pasted, if it can be the path of something on this computer. Explorer copies it in quotes.
    pub fn path(&self, query: &str) -> Option<String> {
        let q = query.trim().trim_matches('"').replace('/', "\\");
        let p = q.trim_end_matches('\\');
        if p.len() == 2 && q.len() > 2 && self.sound(&format!("{p}\\x")) {
            return Some(format!("{p}\\"));
        }
        self.sound(p).then(|| p.to_string())
    }
    /// Whether what another program says it has found may be shown. `own` is what it was asked for. That program knows more than Windows lets people see,
    /// and nobody can say who it really is.
    pub fn allowed(&self, path: &str, own: bool) -> bool {
        if !self.sound(path) {
            return false;
        }
        let low = path.to_lowercase();
        let under = |d: &str| !d.is_empty() && within(&low, &d.to_lowercase());
        let mine = under(&self.home) || self.known.iter().any(|k| under(k));
        let top = low[3..].split('\\').next().unwrap_or("");
        let of_the_disk = top.starts_with('$') || OF_THE_DISK.iter().any(|d| top.strip_prefix(&d.to_lowercase()).is_some_and(|r| r.is_empty() || r.starts_with('.')));
        let others = || self.everybody().is_some_and(under) && !self.public().is_some_and(|p| under(&p));
        let hidden = || under(&self.windows) || others();
        of_use(&low) && !low.contains(&BIN.to_lowercase()) && !of_the_disk && mine == own && (mine || !hidden())
    }
    /// Whether a folder is gone into when the names are looked for one by one. What belongs to programs is not.
    pub fn enters(&self, path: &str, own: bool) -> bool {
        const OF_PROGRAMS: [&str; 4] = ["Program Files", "Program Files (x86)", "ProgramData", "PerfLogs"];
        let name = path.rsplit('\\').next().unwrap_or(path);
        let of_programs = || path.len() == name.len() + 3 && OF_PROGRAMS.iter().any(|p| p.eq_ignore_ascii_case(name));
        let parts = || PARTS.iter().any(|p| p.eq_ignore_ascii_case(name));
        !name.starts_with('.') && !parts() && !of_programs() && self.allowed(path, own)
    }
    /// The question to Everything. In quotes a word is only a word, with a backslash it is about the folder, and `<` and `>` are brackets.
    /// `exact`: only what is called just that, with any ending. Something hidden has to be called for by its whole name.
    pub fn question(&self, words: &[String], own: bool, exact: bool) -> String {
        const SEEN: &str = "!attrib:h !attrib:s";
        let (on, not) = (|p: &str| format!("\"{p}\""), |p: &str| format!("!\"{p}\""));
        let of_user = || [&self.home].into_iter().chain(&self.known).map(|d| format!("{d}\\"));
        let mut all = vec![];
        if own {
            let v: Vec<String> = of_user().map(|d| on(&d)).collect();
            all.push(if v.len() > 1 { format!("<{}>", v.join("|")) } else { v.concat() });
        } else {
            match (self.everybody(), self.public()) {
                (Some(up), Some(p)) => all.push(format!("<{}|{}>", not(&format!("{up}\\")), on(&format!("{p}\\")))),
                _ => all.push(not(&format!("{}\\", self.home))),
            }
            all.extend(self.known.iter().chain([&self.windows]).filter(|d| !d.is_empty()).map(|d| not(&format!("{d}\\"))));
            all.push(not(BIN));
        }
        all.extend(OF_NO_USE.iter().map(|p| not(p)));
        all.extend(PARTS.iter().map(|p| not(&format!("\\{p}\\"))));
        if exact {
            let name = words.join(" ");
            all.push(format!("<wfn:\"{name}\"|<startwith:\"{name}.\" {SEEN}>>"));
        } else {
            all.push(SEEN.into());
            all.extend(words.iter().map(|w| on(w)));
        }
        all.join(" ")
    }
}

/// The best first: what is part of something bigger comes last, then it is the name that counts. Among equals the order stays, and that is the newest first.
fn arrange(hits: &mut [Hit], typed: &Typed) {
    hits.sort_by_cached_key(|h| typed.place(h));
}
/// What was typed, as it is compared with names.
struct Typed {
    words: Vec<String>,
    all: String,
}
impl Typed {
    fn new(query: &str) -> Typed {
        let words: Vec<String> = words(query).iter().map(|w| folded(w)).collect();
        Typed { all: words.join(" "), words }
    }
    fn place(&self, h: &Hit) -> (bool, u8) {
        (part(&h.path), rank(&folded(&h.name), h.folder, &self.words, &self.all))
    }
    /// It is called that, begins with it, or has words that do.
    fn good(&self, h: &Hit) -> bool {
        self.place(h) < (false, WEAK)
    }
}
fn part(path: &str) -> bool {
    // A folder of that name is still something to find.
    path.rsplit_once('\\').is_some_and(|(dir, _)| dir.split('\\').any(|d| PARTS.iter().any(|p| d.eq_ignore_ascii_case(p))))
}
const WEAK: u8 = 3;
fn rank(name: &str, folder: bool, words: &[String], all: &str) -> u8 {
    let stem = name.rsplit_once('.').map(|(s, _)| s).filter(|s| !folder && !s.is_empty()).unwrap_or(name);
    let starts = |w: &String| name.match_indices(w.as_str()).any(|(i, _)| !name[..i].chars().next_back().is_some_and(char::is_alphanumeric));
    match () {
        _ if name == all || stem == all => 0,
        _ if name.starts_with(all) => 1,
        _ if words.iter().all(starts) => 2,
        _ => WEAK,
    }
}
/// Whether that is the name, and not only a part of it.
pub fn called(name: &str, query: &str) -> bool {
    folded(name) == folded(query.trim())
}

/// What somebody gets who opens it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Folder,
    File,
    Program,
    Script,
    /// It leads to something else, and its picture is that of the other thing.
    Shortcut,
}
pub fn kind(name: &str, folder: bool) -> Kind {
    const RUNS: [&str; 13] = ["exe", "com", "scr", "pif", "msi", "msp", "msix", "appx", "msc", "cpl", "jar", "reg", "application"];
    const SAYS: [&str; 14] = ["bat", "cmd", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "py", "pyw", "sh"];
    // Windows does not see the dots and spaces behind a name.
    let end = name.trim_end_matches(['.', ' ']).rsplit_once('.').map_or(String::new(), |(_, e)| e.to_lowercase());
    match end.as_str() {
        _ if folder => Kind::Folder,
        "lnk" | "url" | "website" | "appref-ms" | "scf" | "library-ms" | "search-ms" => Kind::Shortcut,
        e if RUNS.contains(&e) => Kind::Program,
        e if SAYS.contains(&e) => Kind::Script,
        _ => Kind::File,
    }
}
/// A name as it is shown. What turns the direction of writing around could hide which ending it has, and so could a long gap.
pub fn shown(name: &str) -> String {
    let unseen = |c: char| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}')
    };
    // These take up room and show nothing either.
    let empty = |c: char| c.is_whitespace() || matches!(c, '\u{115f}' | '\u{1160}' | '\u{2800}' | '\u{3164}' | '\u{ffa0}');
    let (mut out, mut gap) = (String::with_capacity(name.len()), String::new());
    for c in name.chars().filter(|c| !unseen(*c)) {
        if empty(c) {
            gap.push(c);
            continue;
        }
        out += &close(&gap);
        gap.clear();
        out.push(c);
    }
    out + &close(&gap)
}
fn close(gap: &str) -> String {
    if gap.chars().count() > 2 {
        " … ".into()
    } else {
        gap.into()
    }
}
/// A name that is too long for its place loses something in the middle, so that its ending can still be read.
pub fn shorten(name: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(name) {
        return name.into();
    }
    let c: Vec<char> = name.chars().collect();
    // The ending with its dot and a little of what is before it. What is long there is no ending.
    let end = c.iter().rposition(|c| *c == '.').map_or(0, |at| c.len() - at).min(12) + 3;
    let tail: String = c[c.len().saturating_sub(end)..].iter().collect();
    let (mut least, mut most) = (0, c.len().saturating_sub(end));
    let cut = |n: usize| format!("{}…{tail}", c[..n].iter().collect::<String>().trim_end());
    while least < most {
        let n = (least + most).div_ceil(2);
        if fits(&cut(n)) {
            least = n;
        } else {
            most = n - 1;
        }
    }
    cut(least)
}

/// What to open for something that was found, by what the disk says about it `now`. Without its file Windows would add an ending of its own and start
/// that, and whoever chose a folder did not want to start anything.
pub fn opens(path: &str, folder: bool, now: Option<bool>) -> Option<String> {
    match now? {
        true => Some(format!("{}\\", path.trim_end_matches('\\'))),
        false => (!folder).then(|| path.to_string()),
    }
}

/// Why Everything is there and not asked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    /// It is still reading the disks.
    Loading,
    /// It did not answer in time, or what it said makes no sense.
    Silent,
}
/// Who finds the files.
#[derive(Clone, Debug, PartialEq)]
pub enum Finder {
    /// With its version, if it tells.
    Everything(String),
    Windows(Option<Why>),
}

/// How Windows is asked. Its index is made for the first two and has to go through all names for the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    /// It is called just that, with any ending.
    Exact,
    /// A word of the name starts with it.
    Starts,
    Anywhere,
}
/// What the disk says about a path.
#[derive(Clone, Debug, PartialEq)]
pub enum Disk {
    There {
        /// Where it really is, whatever way leads there.
        real: String,
        folder: bool,
    },
    Gone,
    /// It is not let in, or would have to ask another computer.
    Silent,
}
pub trait Ask {
    /// `None` if it does not run.
    fn everything(&mut self, own: bool, exact: bool) -> Option<Result<Vec<Hit>, Why>>;
    fn windows(&mut self, own: bool, how: How, max: usize) -> Vec<Hit>;
    /// Go through the folders themselves for a moment, and give back what was found in it, the newest first. The next time it goes on from there.
    /// `None` if nothing is left, or it has taken long enough.
    fn walk(&mut self, own: bool) -> Option<Vec<Hit>>;
    fn disk(&mut self, path: &str) -> Disk;
    /// Whether anybody still wants to know.
    fn current(&self) -> bool;
    fn show(&mut self, found: &[Hit]);
}
/// Ask one after the other until there is enough. Each time there is more, all of it is shown, and what was there stays where it is.
/// So a name that only has it somewhere inside waits until everybody was asked for better ones.
/// Says why Everything was of no help, if it was asked and was not.
pub fn find(ask: &mut impl Ask, places: &Places, query: &str, mut everything: bool) -> Option<Why> {
    let path = places.path(query);
    if let Some(path) = path.clone() {
        if let Disk::There { folder, .. } = ask.disk(&path) {
            let name = path.rsplit('\\').next().filter(|n| !n.is_empty()).unwrap_or(&path).to_string();
            ask.show(&[Hit { name, path, folder }]);
            return None;
        }
    }
    let typed = Typed::new(query);
    if typed.words.is_empty() {
        return None;
    }
    let typed_words = typed.words.clone();
    let (mut list, mut bad) = (List { typed, found: vec![], real: vec![] }, None);
    // Those who have to wait, and whether nobody else needs to be asked.
    let (mut weak, mut answered) = ([vec![], vec![]], [false; 2]);
    for (i, own) in [true, false].into_iter().enumerate() {
        let wanted = |l: &List, a: &dyn Fn() -> bool| l.found.len() < MAX && a();
        for exact in [true, false] {
            if !everything || !wanted(&list, &|| ask.current()) {
                break;
            }
            match ask.everything(own, exact) {
                None => everything = false,
                Some(Ok(mut v)) => {
                    v.retain(|h| places.allowed(&h.path, own));
                    // It may not have been told to read the disk the user's files are on.
                    answered[i] |= !own || !v.is_empty();
                    weak[i].extend(list.add(ask, v));
                }
                // Somebody who has typed on did not wait for the answer.
                Some(Err(why)) => (everything, bad) = (false, ask.current().then_some(why)),
            }
        }
        if !answered[i] && wanted(&list, &|| ask.current()) {
            let v = quick(ask, own, &list.typed);
            weak[i].extend(list.add(ask, v));
        }
    }
    list.fill(ask, weak.concat());
    for (i, own) in [true, false].into_iter().enumerate() {
        // Words with digits would only be asked for what has been answered, and no name has all the words of a path that somebody is still typing.
        let new = path.is_none() && list.typed.words.iter().any(|w| quick_by_letters(w));
        if new && !answered[i] && list.found.len() < MAX && ask.current() {
            let v = useful_of(ask.windows(own, How::Anywhere, CHOICE));
            list.fill(ask, v);
        }
        while path.is_none() && worth_a_walk(&typed_words) && !answered[i] && list.found.len() < MAX && ask.current() {
            let Some(v) = ask.walk(own) else { break };
            list.fill(ask, useful_of(v));
        }
    }
    bad
}
fn useful_of(mut v: Vec<Hit>) -> Vec<Hit> {
    v.retain(|h| useful(&h.path));
    v
}
/// What the index of Windows knows at once. It gives the newest, so where there are more than it was asked for the best may be missing. Then it is
/// asked for the very name too, and that before anything is shown, as what is shown stays where it is.
fn quick(ask: &mut impl Ask, own: bool, typed: &Typed) -> Vec<Hit> {
    let mut choose = |how| {
        let v = ask.windows(own, how, CHOICE);
        let full = v.len() >= CHOICE;
        let v = useful_of(v);
        // Parts of something bigger, by the thousand, push out everything else.
        if full && v.iter().filter(|h| !part(&h.path)).count() < MAX && ask.current() {
            return (useful_of(ask.windows(own, how, MANY)), true);
        }
        (v, full)
    };
    let (mut v, full) = choose(How::Starts);
    // A name with signs may be made of other words for the index than for people.
    if full || typed.words.iter().any(|w| !w.chars().all(char::is_alphanumeric)) {
        v.splice(0..0, choose(How::Exact).0);
    }
    v
}
/// What is shown.
struct List {
    typed: Typed,
    found: Vec<Hit>,
    /// Where each of them really is.
    real: Vec<String>,
}
impl List {
    /// Show the good ones. Gives back the others.
    fn add(&mut self, ask: &mut impl Ask, v: Vec<Hit>) -> Vec<Hit> {
        let (good, weak) = v.into_iter().partition(|h| self.typed.good(h));
        self.fill(ask, good);
        weak
    }
    fn fill(&mut self, ask: &mut impl Ask, mut more: Vec<Hit>) {
        arrange(&mut more, &self.typed);
        let was = self.found.len();
        for mut h in more {
            if self.found.len() >= MAX || !ask.current() {
                break;
            }
            let low = h.path.to_lowercase();
            if self.found.iter().any(|f| f.path.to_lowercase() == low) {
                continue;
            }
            // One file can be found by several ways, and an index may not know yet that one is gone.
            let real = match ask.disk(&h.path) {
                Disk::There { real, folder } => {
                    h.folder = folder;
                    real.to_lowercase()
                }
                Disk::Gone => continue,
                Disk::Silent => low,
            };
            if !self.real.contains(&real) {
                self.found.push(h);
                self.real.push(real);
            }
        }
        if self.found.len() > was && ask.current() {
            ask.show(&self.found);
        }
    }
}

/// After it did not answer, nobody should have to wait for that again with the next letter.
pub fn rests(failed: Option<Instant>, now: Instant) -> bool {
    failed.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(60))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(path: &str) -> Hit {
        Hit { name: path.rsplit('\\').next().unwrap().into(), path: path.into(), folder: false }
    }
    fn hits(p: &[&str]) -> Vec<Hit> {
        p.iter().map(|p| hit(p)).collect()
    }
    fn paths(v: &[Hit]) -> Vec<&str> {
        v.iter().map(|h| h.path.as_str()).collect()
    }
    fn places() -> Places {
        Places::new(r"C:\Users\Ada", &[], r"C:\Windows", vec!['C', 'D'])
    }

    #[test]
    fn what_is_typed_is_only_words() {
        assert_eq!(words("  harbour  plan "), ["harbour", "plan"]);
        assert_eq!(words(r#"content:"x" a|b !c <d> *.* \\srv\x"#), ["content", "x", "ab", "!c", "d", ".", "srv", "x"]);
        assert_eq!(words("План 2027 \u{1}"), ["План", "2027"]);
        assert!(words(r#" " * ? \ "#).is_empty());
    }
    #[test]
    fn what_parts_a_path_parts_words() {
        assert_eq!(words("docs/plan a:b"), ["docs", "plan", "a", "b"]);
        assert_eq!(words(r"D:\Harbour\plan.txt"), ["D", "Harbour", "plan.txt"]);
    }
    #[test]
    fn a_path_is_a_path() {
        let p = places();
        for (q, is) in [(r"C:\Users\Ada\plan.txt", r"C:\Users\Ada\plan.txt"), (r#" "d:\My files\plan.txt" "#, r"d:\My files\plan.txt"), ("C:/Users/Ada/", r"C:\Users\Ada"), (r"D:\", r"D:\")] {
            assert_eq!(p.path(q).as_deref(), Some(is), "{q}");
        }
        for q in [
            "",
            "plan",
            "C:",
            r"C:plan",
            r"\\srv\share\plan.txt",
            "//srv/plan",
            r"\\?\C:\plan.txt",
            r"E:\plan.txt",
            r"C:\a\..\b",
            r"C:\a\\b",
            r"C:\a*",
            r"C:\a:b",
            "https://example.org/a",
            r"\plan.txt",
        ] {
            assert_eq!(p.path(q), None, "{q}");
        }
    }
    #[test]
    fn the_question_to_everything() {
        const USELESS: &str = r#"!"\AppData\" !"\Start Menu\" !"\node_modules\" !"\site-packages\" !"\__pycache__\" !"\.git\""#;
        const SEEN: &str = "!attrib:h !attrib:s";
        let w = words("harbour plan!");
        assert_eq!(places().question(&w, true, false), format!(r#""C:\Users\Ada\" {USELESS} {SEEN} "harbour" "plan!""#));
        assert_eq!(places().question(&w, false, false), format!(r#"<!"C:\Users\"|"C:\Users\Public\"> !"C:\Windows\" !"\$Recycle.Bin\" {USELESS} {SEEN} "harbour" "plan!""#));
        assert_eq!(places().question(&w, true, true), format!(r#""C:\Users\Ada\" {USELESS} <wfn:"harbour plan!"|<startwith:"harbour plan!." {SEEN}>>"#), "its whole name finds also what is hidden");
        let alone = Places::new(r"D:\Ada\", &[], "", vec!['D']);
        assert_eq!(alone.question(&w[..1], true, false), format!(r#""D:\Ada\" {USELESS} {SEEN} "harbour""#));
        assert_eq!(alone.question(&w[..1], false, false), format!(r#"!"D:\Ada\" !"\$Recycle.Bin\" {USELESS} {SEEN} "harbour""#), "the disk of the user is not that of everybody");
        let moved = Places::new(r"C:\Users\Ada", &[r"D:\Documents\".into()], r"C:\Windows", vec!['C', 'D']);
        assert!(moved.question(&w, true, false).starts_with(r#"<"C:\Users\Ada\"|"D:\Documents\"> "#));
        assert!(moved.question(&w, false, false).contains(r#" !"D:\Documents\" "#));
    }
    #[test]
    fn folders_of_the_user_are_his_wherever_they_are() {
        let of = |k: &[&str]| Places::new(r"C:\Users\Ada", &k.iter().map(|k| k.to_string()).collect::<Vec<_>>(), r"C:\Windows", vec!['C', 'D']);
        let p = of(&[r"C:\Users\Ada\Desktop", r"D:\Cloud\", r"d:\cloud\Pictures", r"D:\CLOUD", r"\\srv\home\Music", r"E:\Videos"]);
        assert_eq!(p.known, [r"D:\Cloud"]);
        assert!(p.allowed(r"D:\Cloud\plan.txt", true) && !p.allowed(r"D:\Cloud\plan.txt", false) && p.allowed(r"D:\Other\plan.txt", false));
        // One that holds everything would make everything theirs.
        assert!(of(&[r"C:\", r"C:\Users", r"C:\Windows"]).known.is_empty());
        let disk = of(&[r"D:\"]);
        assert!(disk.allowed(r"D:\plan.txt", true) && !disk.allowed(r"D:\$RECYCLE.BIN\S-1\plan.txt", true));
    }
    #[test]
    fn what_another_program_may_show() {
        let p = places();
        for ok in [r"C:\Users\Ada\plan.txt", r"c:\users\ADA\Documents\a b\plan.txt", r"C:\Users\Ada\.ssh"] {
            assert!(p.allowed(ok, true) && !p.allowed(ok, false), "{ok}");
        }
        for ok in [r"D:\Harbour\plan.txt", r"C:\plan.txt", r"C:\WindowsOld\plan.txt", r"C:\Users\Public\plan.txt", r"D:\Recovery plans\plan.txt", r"D:\old\Windows.old\plan.txt"] {
            assert!(p.allowed(ok, false) && !p.allowed(ok, true), "{ok}");
        }
        let not = [
            r"C:\Users\Ada\AppData\Local\plan.txt",
            r"C:\Users\Ada\appdata\local\plan.txt",
            r"C:\ProgramData\Microsoft\Windows\Start Menu\Plan.lnk",
            r"C:\Users\Bob\plan.txt",
            r"C:\Users\Adam\plan.txt",
            r"C:\Windows.old\Users\Bob\plan.txt",
            r"C:\windows.old.000\plan.txt",
            r"C:\System Volume Information\plan.txt",
            r"C:\$Extend\$UsnJrnl",
            r"C:\$WinREAgent\plan.txt",
            r"D:\Recovery\plan.txt",
            r"C:\Windows\System32\plan.dll",
            r"D:\$RECYCLE.BIN\S-1\plan.txt",
            r"E:\plan.txt",
            r"\\server\share\plan.txt",
            r"\\?\C:\plan.txt",
            r"C:plan.txt",
            r"C:\",
            "C:",
            "",
            "plan.txt",
            r"C:\Users\Ada\..\Bob\plan.txt",
            r"C:\Users\Ada\x\\plan.txt",
            r"C:\Users\Ada\plan.txt:hidden",
            "C:\\Users\\Ada\\plan\n.txt",
            "https://example.org/plan",
            "ü:\\plan",
        ];
        for bad in not {
            assert!(!p.allowed(bad, true) && !p.allowed(bad, false), "{bad}");
        }
    }
    #[test]
    fn what_windows_finds_keeps_its_rules() {
        assert!(useful(r"C:\Users\Public\plan.txt") && useful(r"C:\Users\Ada\plan.txt"));
        assert!(!useful(r"C:\Users\Ada\AppData\plan.txt") && !useful(r"C:\x\START MENU\plan.lnk") && !useful(""));
    }
    #[test]
    fn the_best_name_is_first_and_the_newest_among_equals() {
        let mut v = hits(&[r"C:\a\xplanx.txt", r"C:\a\my plan.txt", r"C:\a\planner.txt", r"C:\a\plans old.txt", r"C:\a\Plan.txt", r"C:\node_modules\a\plan.js", r"C:\a\plan"]);
        arrange(&mut v, &Typed::new("plan"));
        assert_eq!(paths(&v), [r"C:\a\Plan.txt", r"C:\a\plan", r"C:\a\planner.txt", r"C:\a\plans old.txt", r"C:\a\my plan.txt", r"C:\a\xplanx.txt", r"C:\node_modules\a\plan.js"]);
        let mut v = hits(&[r"C:\a\plan of the harbour.txt", r"C:\a\Harbour  plan.txt", r"C:\a\harbour plan.txt"]);
        arrange(&mut v, &Typed::new("harbour plan"));
        assert_eq!(v[0].name, "harbour plan.txt");
        let mut v = hits(&[r"C:\a\zresume.txt", r"C:\a\Résumé.txt"]);
        arrange(&mut v, &Typed::new("resume"));
        assert_eq!(v[0].name, "Résumé.txt");
        let mut v = hits(&[r"C:\a\x.git", r"C:\a\.git"]);
        arrange(&mut v, &Typed::new(".git"));
        assert_eq!(v[0].name, ".git", "the folder itself is no part");
    }

    #[derive(Default)]
    struct Fake {
        absent: bool,
        everything: Option<Why>,
        mine: Vec<Hit>,
        other: Vec<Hit>,
        starts: Vec<Hit>,
        anywhere: Vec<Hit>,
        asked: Vec<String>,
        shown: Vec<Vec<Hit>>,
        /// What is at the other end of a way.
        ways: Vec<(&'static str, Disk)>,
        /// Something else is typed after so many questions.
        typed: Option<usize>,
    }
    impl Ask for Fake {
        fn everything(&mut self, own: bool, exact: bool) -> Option<Result<Vec<Hit>, Why>> {
            self.asked.push(format!("everything {own}{}", if exact { " exact" } else { "" }));
            if self.absent {
                return None;
            }
            let all = if own { self.mine.clone() } else { self.other.clone() };
            Some(self.everything.map_or(Ok(if exact { vec![] } else { all }), Err))
        }
        fn windows(&mut self, own: bool, how: How, max: usize) -> Vec<Hit> {
            self.asked.push(format!("windows {own} {how:?}{}", if max > CHOICE { " more" } else { "" }));
            let v = if how == How::Anywhere { &self.anywhere } else { &self.starts };
            v.iter().filter(|h| h.path.starts_with(r"C:\Users\Ada\") == own && (how != How::Exact || is_called(h, "plan"))).take(max).cloned().collect()
        }
        /// One at a time.
        fn walk(&mut self, own: bool) -> Option<Vec<Hit>> {
            let n = self.asked.iter().filter(|a| **a == format!("walk {own}")).count();
            self.asked.push(format!("walk {own}"));
            self.anywhere.iter().filter(|h| h.path.starts_with(r"C:\Users\Ada\") == own).nth(n).map(|h| vec![h.clone()])
        }
        fn disk(&mut self, path: &str) -> Disk {
            self.ways.iter().find(|w| w.0 == path).map_or(Disk::There { real: path.into(), folder: false }, |w| w.1.clone())
        }
        fn current(&self) -> bool {
            self.typed.is_none_or(|n| self.asked.len() < n)
        }
        fn show(&mut self, found: &[Hit]) {
            self.shown.push(found.to_vec());
        }
    }
    fn is_called(h: &Hit, name: &str) -> bool {
        let low = h.name.to_lowercase();
        low == name || low.starts_with(&format!("{name}."))
    }
    fn mine(n: usize, name: &str) -> Vec<Hit> {
        (0..n).map(|i| hit(&format!(r"C:\Users\Ada\{name}{i}.txt"))).collect()
    }

    #[test]
    fn windows_is_asked_the_quick_question_first() {
        let mut f = Fake { starts: mine(20, "plan"), ..Default::default() };
        assert_eq!(find(&mut f, &places(), "plan", false), None);
        assert_eq!((f.asked, f.shown.len(), f.shown[0].len()), (vec!["windows true Starts".to_string()], 1, MAX));
        // The slow one only adds, and nothing moves.
        let mut any = mine(3, "plan");
        any.extend(mine(2, "xplan"));
        let mut f = Fake { starts: mine(3, "plan"), anywhere: any, ..Default::default() };
        find(&mut f, &places(), "plan", false);
        assert_eq!(f.asked, ["windows true Starts", "windows false Starts", "windows true Anywhere", "windows false Anywhere"]);
        assert_eq!(f.shown.iter().map(Vec::len).collect::<Vec<_>>(), [3, 5]);
        assert_eq!(f.shown[0], f.shown[1][..3]);
    }
    #[test]
    fn a_word_with_a_digit_is_never_looked_for_inside_others() {
        for q in ["2027", "plan2", "v2 7", "٧"] {
            let mut f = Fake::default();
            find(&mut f, &places(), q, false);
            assert!(!f.asked.iter().any(|a| a.contains("Anywhere")), "{q}");
        }
        let mut f = Fake::default();
        find(&mut f, &places(), "plan 2027", false);
        assert!(f.asked.iter().any(|a| a.ends_with("Anywhere")), "the other word may be");
        assert!(quick_by_letters("plan") && quick_by_letters("план") && !quick_by_letters("IMG_1") && !quick_by_letters("٧"));
    }
    #[test]
    fn then_the_folders_are_gone_through() {
        let inside = hits(&[r"C:\Users\Ada\IMG2027.jpg", r"C:\Users\Ada\a\b\c\X2027.jpg"]);
        let mut f = Fake { starts: hits(&[r"C:\Users\Ada\2027.txt"]), anywhere: inside.clone(), ..Default::default() };
        find(&mut f, &places(), "2027", false);
        assert_eq!(f.asked, ["windows true Starts", "windows false Starts", "walk true", "walk true", "walk true", "walk false"]);
        assert_eq!(f.shown.iter().map(Vec::len).collect::<Vec<_>>(), [1, 2, 3], "what is found is there at once");
        assert_eq!(f.shown[2][1..], inside);
        let mut f = Fake { anywhere: mine(20, "x2027"), ..Default::default() };
        find(&mut f, &places(), "2027", false);
        assert_eq!(f.asked.iter().filter(|a| a.starts_with("walk")).count(), MAX, "and then it is enough");
        // Not where there is enough, where Everything has answered, for a path, for what has no digit, or for a sign or two.
        let walked = |mut f: Fake, q: &str, everything| {
            find(&mut f, &places(), q, everything);
            f.asked.iter().any(|a| a.starts_with("walk"))
        };
        assert!(!walked(Fake { starts: mine(20, "2027"), ..Default::default() }, "2027", false));
        let all = || Fake { mine: mine(1, "2027"), other: mine(1, "2027"), ..Default::default() };
        assert!(!walked(all(), "2027", true) && !walked(Fake::default(), r"C:\Users\Ada\2027", false));
        for (q, yes) in [("plan", false), ("27", false), ("v2", false), ("v27", true), ("plan 2", true)] {
            assert_eq!(walked(Fake::default(), q, false), yes, "{q}");
        }
        let w = Wanted::new(&words("plan 27"));
        assert!(w.is("PLAN2027.txt") && !w.is("plan.txt") && !w.is("2027.txt") && Wanted::new(&words("plan")).is("My Plan"));
    }
    #[test]
    fn what_is_gone_through() {
        let p = Places::new(r"C:\Users\Ada", &[r"D:\Documents".into()], r"C:\Windows", vec!['C', 'D']);
        for d in [r"C:\Users\Ada\Pictures", r"D:\Documents\2027"] {
            assert!(p.enters(d, true) && !p.enters(d, false), "{d}");
        }
        for d in [r"D:\Photos", r"C:\Work", r"D:\Work\Program Files", r"C:\Users\Public\Music"] {
            assert!(p.enters(d, false) && !p.enters(d, true), "{d}");
        }
        for d in [r"C:\Program Files", r"C:\programdata", r"C:\Windows\System32", r"C:\Users\Bob", r"C:\$Recycle.Bin", r"D:\System Volume Information", r"E:\x", r"C:\Users\Ada"] {
            assert!(!p.enters(d, false) && !p.enters(d, true), "{d}");
        }
        for d in [r"C:\Users\Ada\.cargo", r"C:\Users\Ada\code\node_modules", r"C:\Users\Ada\AppData\Local"] {
            assert!(!p.enters(d, true), "{d}");
        }
    }
    /// The index gives the newest, and there are more than it was asked for.
    #[test]
    fn the_very_name_is_found_among_many_newer_ones() {
        let old = hit(r"C:\Users\Ada\Plan.txt");
        for everything in [false, true] {
            let many = || (0..600).map(|i| hit(&format!(r"C:\Users\Ada\plan draft {i}.txt"))).chain([old.clone()]).collect::<Vec<_>>();
            let mut f = Model { all: many(), everything, ..Default::default() };
            find(&mut f, &places(), "plan", everything);
            assert_eq!(f.shown[0], old, "{everything}");
            assert_eq!(f.shown.len(), MAX);
        }
        // Only then is there a second question, and for a name whose words may be others to the index.
        let mut f = Fake { starts: mine(3, "plan"), ..Default::default() };
        find(&mut f, &places(), "plan", false);
        assert!(!f.asked.iter().any(|a| a.contains("Exact")));
        let mut f = Fake::default();
        find(&mut f, &places(), ".plan", false);
        assert_eq!(f.asked[..2], ["windows true Starts", "windows true Exact"]);
    }
    #[test]
    fn parts_of_something_bigger_do_not_push_out_the_rest() {
        let mine = hit(r"C:\Users\Ada\Documents\readme.txt");
        for everything in [false, true] {
            let many = (0..200).map(|i| hit(&format!(r"C:\Users\Ada\code\node_modules\p{i}\README.md"))).chain([mine.clone()]).collect();
            let mut f = Model { all: many, everything, ..Default::default() };
            find(&mut f, &places(), "readme", everything);
            assert_eq!(f.shown[0], mine, "{everything}");
        }
    }
    #[test]
    fn a_good_name_elsewhere_comes_before_eight_weak_ones_at_home() {
        for everything in [false, true] {
            let all = || (0..9).map(|i| hit(&format!(r"C:\Users\Ada\explanation {i}.md"))).chain([hit(r"D:\Documents\Plan.docx")]).collect();
            let mut f = Model { all: all(), everything, ..Default::default() };
            find(&mut f, &places(), "plan", everything);
            assert_eq!((f.shown[0].path.as_str(), f.shown.len()), (r"D:\Documents\Plan.docx", MAX), "{everything}");
            // And first of all where that is a folder of the user.
            let mut f = Model { all: all(), everything, known: vec![r"D:\Documents\".into()], ..Default::default() };
            find(&mut f, &Places::new(r"C:\Users\Ada", &[r"D:\Documents".into()], r"C:\Windows", vec!['C', 'D']), "plan", everything);
            assert_eq!(f.shown[0].path, r"D:\Documents\Plan.docx");
        }
    }
    /// Answers as the real ones do: in the order of `all`, which is the newest first, and no more than are asked for.
    #[derive(Default)]
    struct Model {
        all: Vec<Hit>,
        everything: bool,
        known: Vec<String>,
        shown: Vec<Hit>,
    }
    impl Model {
        fn pick(&self, own: bool, how: How, parts: bool, max: usize) -> Vec<Hit> {
            let own_one = |h: &Hit| h.path.starts_with(r"C:\Users\Ada\") || self.known.iter().any(|k| h.path.starts_with(k));
            let word = ["plan", "readme"].into_iter().find(|w| self.all.iter().any(|h| is_called(h, w))).unwrap();
            let fits = |h: &Hit| match how {
                How::Exact => is_called(h, word),
                How::Starts => folded(&h.name).split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(word)),
                How::Anywhere => folded(&h.name).contains(word),
            };
            self.all.iter().filter(|h| own_one(h) == own && fits(h) && (parts || !part(&h.path))).take(max).cloned().collect()
        }
    }
    impl Ask for Model {
        fn everything(&mut self, own: bool, exact: bool) -> Option<Result<Vec<Hit>, Why>> {
            self.everything.then(|| Ok(self.pick(own, if exact { How::Exact } else { How::Anywhere }, false, 500)))
        }
        fn windows(&mut self, own: bool, how: How, max: usize) -> Vec<Hit> {
            self.pick(own, how, true, max)
        }
        fn walk(&mut self, _: bool) -> Option<Vec<Hit>> {
            None
        }
        fn disk(&mut self, _: &str) -> Disk {
            Disk::Silent
        }
        fn current(&self) -> bool {
            true
        }
        fn show(&mut self, found: &[Hit]) {
            assert!(found.starts_with(&self.shown), "nothing moves");
            self.shown = found.to_vec();
        }
    }
    #[test]
    fn own_files_come_before_those_from_elsewhere() {
        let mut f = Fake { mine: hits(&[r"C:\Users\Ada\my big plan.txt"]), other: hits(&[r"D:\plan"]), ..Default::default() };
        assert_eq!(find(&mut f, &places(), "plan", true), None);
        assert_eq!(f.asked, ["everything true exact", "everything true", "everything false exact", "everything false"]);
        assert_eq!(paths(f.shown.last().unwrap()), [r"C:\Users\Ada\my big plan.txt", r"D:\plan"]);
    }
    #[test]
    fn enough_is_enough() {
        let mut f = Fake { mine: mine(30, "plan"), other: hits(&[r"D:\plan"]), ..Default::default() };
        find(&mut f, &places(), "plan", true);
        assert_eq!((f.asked.len(), f.shown.len(), f.shown[0].len()), (2, 1, MAX));
    }
    #[test]
    fn windows_helps_when_everything_does_not() {
        for why in [Why::Loading, Why::Silent] {
            let mut f = Fake { everything: Some(why), starts: mine(2, "plan"), ..Default::default() };
            assert_eq!(find(&mut f, &places(), "plan", true), Some(why));
            assert_eq!(f.asked.iter().filter(|a| a.starts_with("everything")).count(), 1, "and it is not asked twice");
            assert_eq!(f.shown[0].len(), 2);
        }
        let mut f = Fake { absent: true, starts: mine(2, "plan"), ..Default::default() };
        assert_eq!(find(&mut f, &places(), "plan", true), None, "that it does not run is no fault");
        assert_eq!(f.asked.iter().filter(|a| a.starts_with("everything")).count(), 1);
        // It knows nothing of the user's disk, or only what may not be shown.
        for m in [vec![], hits(&[r"C:\Users\Bob\plan.txt", r"C:\Users\Ada\AppData\plan.txt"])] {
            let mut f = Fake { mine: m, starts: mine(2, "plan"), other: hits(&[r"D:\plan", r"\\srv\plan"]), ..Default::default() };
            assert_eq!(find(&mut f, &places(), "plan", true), None);
            assert_eq!(f.asked, ["everything true exact", "everything true", "windows true Starts", "everything false exact", "everything false", "windows true Anywhere"]);
            assert_eq!(paths(f.shown.last().unwrap()), [r"C:\Users\Ada\plan0.txt", r"C:\Users\Ada\plan1.txt", r"D:\plan"]);
        }
    }
    #[test]
    fn nothing_is_said_or_asked_once_something_else_is_typed() {
        for everything in [true, false] {
            let mut f = Fake { typed: Some(1), mine: mine(3, "plan"), starts: mine(3, "plan"), anywhere: mine(8, "plan"), ..Default::default() };
            find(&mut f, &places(), "plan", everything);
            assert_eq!((f.asked.len(), f.shown.len()), (1, 0));
        }
        let mut f = Fake { typed: Some(1), everything: Some(Why::Silent), ..Default::default() };
        assert_eq!(find(&mut f, &places(), "plan", true), None, "nobody waited for it, so it was not too slow");
    }
    #[test]
    fn the_same_file_is_there_once() {
        let mut f = Fake { starts: hits(&[r"C:\Users\Ada\Plan.txt"]), anywhere: hits(&[r"c:\users\ada\PLAN.txt", r"C:\Users\Ada\plan.txt"]), ..Default::default() };
        find(&mut f, &places(), "plan", false);
        assert_eq!(f.shown.last().unwrap().len(), 1);
        // Two ways to one place, one that is gone, and one that turns out to be a folder.
        let real = |p: &str, folder| Disk::There { real: p.into(), folder };
        let ways = vec![(r"C:\Users\Ada\Link\plan.txt", real(r"c:\users\ada\plan.TXT", false)), (r"C:\Users\Ada\old plan", Disk::Gone), (r"C:\Users\Ada\plans", real(r"C:\Users\Ada\plans", true))];
        let mut f = Fake { starts: hits(&[r"C:\Users\Ada\plan.txt", r"C:\Users\Ada\Link\plan.txt", r"C:\Users\Ada\old plan", r"C:\Users\Ada\plans"]), ways, ..Default::default() };
        find(&mut f, &places(), "plan", false);
        let v = f.shown.last().unwrap();
        assert_eq!((paths(v), v[1].folder), (vec![r"C:\Users\Ada\plan.txt", r"C:\Users\Ada\plans"], true));
    }
    #[test]
    fn a_path_that_is_there_is_all_there_is_to_say() {
        let ways = vec![(r"D:\Harbour", Disk::There { real: r"D:\Harbour".into(), folder: true })];
        let mut f = Fake { ways, ..Default::default() };
        find(&mut f, &places(), r#""D:\Harbour\""#, true);
        assert_eq!((f.asked.len(), &f.shown[..]), (0, &[vec![Hit { name: "Harbour".into(), path: r"D:\Harbour".into(), folder: true }]][..]));
        for (p, is) in [(r"D:\Gone\plan", Disk::Gone), (r"D:\Gone\plan", Disk::Silent)] {
            let mut f = Fake { ways: vec![(p, is)], starts: mine(1, "plan"), ..Default::default() };
            find(&mut f, &places(), p, false);
            assert!(!f.asked.is_empty() && !f.asked.iter().any(|a| a.ends_with("Anywhere")), "otherwise its words are looked for, if that is quick");
        }
    }
    #[test]
    fn what_opens_is_said() {
        for (name, folder, is) in [
            ("plan.txt", false, Kind::File),
            ("plan.EXE", false, Kind::Program),
            ("plan.exe", true, Kind::Folder),
            ("plan.pdf.exe. ", false, Kind::Program),
            ("plan.cmd", false, Kind::Script),
            ("Plan.lnk", false, Kind::Shortcut),
            ("exe", false, Kind::File),
        ] {
            assert_eq!(kind(name, folder), is, "{name}");
        }
    }
    #[test]
    fn what_was_a_folder_does_not_start_as_a_program() {
        assert_eq!(opens(r"C:\plan", true, Some(true)).as_deref(), Some(r"C:\plan\"));
        assert_eq!(opens(r"C:\plan", false, Some(true)).as_deref(), Some(r"C:\plan\"));
        assert_eq!(opens(r"C:\plan.txt", false, Some(false)).as_deref(), Some(r"C:\plan.txt"));
        assert_eq!(opens(r"C:\plan.exe", true, Some(false)), None);
        assert_eq!(opens(r"C:\plan.txt", false, None), None);
    }
    #[test]
    fn a_name_hides_nothing() {
        assert_eq!(shown("plan\u{202e}fdp.exe"), "planfdp.exe");
        assert_eq!(shown(&format!("plan.pdf{}.exe", " ".repeat(120))), "plan.pdf … .exe");
        assert_eq!(shown("a\u{3164}\u{2800}\u{a0}b\u{200b}\u{2067}c"), "a … bc");
        for same in ["my plan (2).txt", "a  b", "تقرير الشهر.pdf", "می\u{200c}روم.txt", "👩\u{200d}💻.png"] {
            assert_eq!(shown(same), same);
        }
    }
    #[test]
    fn a_long_name_keeps_its_ending() {
        let fits = |n: usize| move |s: &str| s.chars().count() <= n;
        assert_eq!(shorten("plan.txt", fits(8)), "plan.txt");
        assert_eq!(shorten("a very long name of a plan.txt", fits(16)), "a very l…lan.txt");
        let s = shorten(&format!("{}.exe", "ü".repeat(200)), fits(20));
        assert!(s.ends_with("ü.exe") && s.contains('…') && s.chars().count() == 20, "{s}");
        assert!(shorten(&"x".repeat(50), fits(10)).chars().count() <= 10);
        assert!(shorten("a.exe", |_| false).ends_with(".exe"), "there may be no room at all");
    }
    #[test]
    fn after_a_failure_it_has_a_minute_of_rest() {
        let t = Instant::now();
        assert!(!rests(None, t));
        assert!(rests(Some(t), t) && rests(Some(t), t + Duration::from_secs(59)) && !rests(Some(t), t + Duration::from_secs(60)));
    }
}
