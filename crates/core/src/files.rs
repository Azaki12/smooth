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
/// What programs keep for themselves, and shortcuts to apps, which are found as apps.
const OF_NO_USE: [&str; 2] = [r"\AppData\", r"\Start Menu\"];
const BIN: &str = r"\$Recycle.Bin\";
/// Folders full of parts of something bigger, there by the thousand.
const PARTS: [&str; 4] = ["node_modules", "site-packages", "__pycache__", ".git"];

/// What was typed, without the characters no name can have. To those who are asked they would be commands.
pub fn words(query: &str) -> Vec<String> {
    let odd = |c: char| r#"\/:*?"<>|"#.contains(c) || c.is_control();
    query.split_whitespace().map(|w| w.replace(odd, "")).filter(|w| !w.is_empty()).collect()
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
    /// The folder of Windows itself.
    pub windows: String,
    /// The letters of the disks that are built in.
    pub disks: Vec<char>,
}
impl Places {
    pub fn new(home: &str, windows: &str, disks: Vec<char>) -> Places {
        let end = |s: &str| s.trim_end_matches('\\').to_string();
        Places { home: end(home), windows: end(windows), disks }
    }
    /// The folder with those of everybody, unless the user's own one is right on the disk.
    fn everybody(&self) -> Option<&str> {
        self.home.rsplit_once('\\').map(|(up, _)| up).filter(|up| up.len() > 2)
    }
    /// Whether what another program says it has found may be shown. `own` is what it was asked for. That program knows more than Windows lets people see,
    /// and nobody can say who it really is.
    pub fn allowed(&self, path: &str, own: bool) -> bool {
        let b: Vec<char> = path.chars().take(3).collect();
        let sound = b.len() == 3 && b[1..] == [':', '\\'] && self.disks.iter().any(|d| d.eq_ignore_ascii_case(&b[0]));
        let plain = |p: &str| !p.is_empty() && p != "." && p != ".." && !p.chars().any(|c| "/:*?\"<>|".contains(c) || c.is_control());
        if !sound || !path[3..].split('\\').all(plain) {
            return false;
        }
        let low = path.to_lowercase();
        let under = |d: &str| !d.is_empty() && within(&low, &d.to_lowercase());
        let mine = under(&self.home);
        let hidden = || under(&self.windows) || self.everybody().is_some_and(under) || low.contains(&BIN.to_lowercase());
        of_use(&low) && mine == own && (mine || !hidden())
    }
    /// The question to Everything. In quotes a word is only a word, and with a backslash it is about the folder.
    pub fn question(&self, words: &[String], own: bool) -> String {
        let not = |p: &str| format!("!\"{p}\"");
        let mut all = if own {
            vec![format!("\"{}\\\"", self.home)]
        } else {
            let mut v = vec![not(&format!("{}\\", self.everybody().unwrap_or(&self.home))), not(&format!("{}\\", self.windows)), not(BIN)];
            v.retain(|p| p != "!\"\\\"");
            v
        };
        all.extend(OF_NO_USE.iter().map(|p| not(p)));
        all.extend(words.iter().map(|w| format!("\"{w}\"")));
        all.join(" ")
    }
}

/// The best first: what is part of something bigger comes last, then it is the name that counts. Among equals the order stays, and that is the newest first.
pub fn arrange(hits: &mut [Hit], query: &str) {
    let words: Vec<String> = words(query).iter().map(|w| folded(w)).collect();
    let all = words.join(" ");
    hits.sort_by_cached_key(|h| (part(&h.path), rank(&folded(&h.name), h.folder, &words, &all)));
}
fn part(path: &str) -> bool {
    // A folder of that name is still something to find.
    path.rsplit_once('\\').is_some_and(|(dir, _)| dir.split('\\').any(|d| PARTS.iter().any(|p| d.eq_ignore_ascii_case(p))))
}
fn rank(name: &str, folder: bool, words: &[String], all: &str) -> u8 {
    let stem = name.rsplit_once('.').map(|(s, _)| s).filter(|s| !folder && !s.is_empty()).unwrap_or(name);
    let starts = |w: &String| name.match_indices(w.as_str()).any(|(i, _)| !name[..i].chars().next_back().is_some_and(char::is_alphanumeric));
    match () {
        _ if name == all || stem == all => 0,
        _ if name.starts_with(all) => 1,
        _ if words.iter().all(starts) => 2,
        _ => 3,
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

/// How Windows is asked. Its index is made for the first one and has to go through all names for the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    /// A word of the name starts with it.
    Starts,
    Anywhere,
}
pub trait Ask {
    /// `None` if it does not run.
    fn everything(&mut self, own: bool) -> Option<Result<Vec<Hit>, Why>>;
    fn windows(&mut self, own: bool, how: How, max: usize) -> Vec<Hit>;
    /// Whether anybody still wants to know.
    fn current(&self) -> bool;
    fn show(&mut self, found: &[Hit]);
}
/// Ask one after the other until there is enough. Each time there is more, all of it is shown, and what was there stays where it is.
/// Says why Everything was of no help, if it was asked and was not.
pub fn find(ask: &mut impl Ask, places: &Places, query: &str, mut everything: bool) -> Option<Why> {
    let mut found: Vec<Hit> = vec![];
    let mut bad = None;
    for own in [true, false] {
        let mut answered = false;
        if everything {
            match ask.everything(own) {
                None => everything = false,
                Some(Ok(mut v)) => {
                    v.retain(|h| places.allowed(&h.path, own));
                    // It may not have been told to read the disk the user's files are on.
                    answered = !own || !v.is_empty();
                    add(ask, &mut found, v, query);
                }
                Some(Err(why)) => (everything, bad) = (false, Some(why)),
            }
        }
        for how in [How::Starts, How::Anywhere] {
            if answered || found.len() >= MAX || !ask.current() {
                break;
            }
            let mut v = ask.windows(own, how, CHOICE);
            v.retain(|h| useful(&h.path));
            add(ask, &mut found, v, query);
        }
        if found.len() >= MAX || !ask.current() {
            break;
        }
    }
    bad
}
fn add(ask: &mut impl Ask, found: &mut Vec<Hit>, mut more: Vec<Hit>, query: &str) {
    arrange(&mut more, query);
    let was = found.len();
    for h in more {
        if found.len() < MAX && !found.iter().any(|f| f.path.to_lowercase() == h.path.to_lowercase()) {
            found.push(h);
        }
    }
    if found.len() > was && ask.current() {
        ask.show(found);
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
        Places::new(r"C:\Users\Ada", r"C:\Windows", vec!['C', 'D'])
    }

    #[test]
    fn what_is_typed_is_only_words() {
        assert_eq!(words("  harbour  plan "), ["harbour", "plan"]);
        assert_eq!(words(r#"content:"x" a|b !c <d> *.* \\srv\x"#), ["contentx", "ab", "!c", "d", ".", "srvx"]);
        assert_eq!(words("План 2027 \u{1}"), ["План", "2027"]);
        assert!(words(r#" " * ? \ "#).is_empty());
    }
    #[test]
    fn the_question_to_everything() {
        let w = words("harbour plan!");
        assert_eq!(places().question(&w, true), r#""C:\Users\Ada\" !"\AppData\" !"\Start Menu\" "harbour" "plan!""#);
        assert_eq!(places().question(&w, false), r#"!"C:\Users\" !"C:\Windows\" !"\$Recycle.Bin\" !"\AppData\" !"\Start Menu\" "harbour" "plan!""#);
        let alone = Places::new(r"D:\Ada\", "", vec!['D']);
        assert_eq!(alone.question(&w[..1], true), r#""D:\Ada\" !"\AppData\" !"\Start Menu\" "harbour""#);
        assert_eq!(alone.question(&w[..1], false), r#"!"D:\Ada\" !"\$Recycle.Bin\" !"\AppData\" !"\Start Menu\" "harbour""#, "the disk of the user is not that of everybody");
    }
    #[test]
    fn what_another_program_may_show() {
        let p = places();
        for ok in [r"C:\Users\Ada\plan.txt", r"c:\users\ADA\Documents\a b\plan.txt", r"C:\Users\Ada\.ssh"] {
            assert!(p.allowed(ok, true) && !p.allowed(ok, false), "{ok}");
        }
        for ok in [r"D:\Harbour\plan.txt", r"C:\plan.txt", r"C:\WindowsOld\plan.txt"] {
            assert!(p.allowed(ok, false) && !p.allowed(ok, true), "{ok}");
        }
        let not = [
            r"C:\Users\Ada\AppData\Local\plan.txt",
            r"C:\Users\Ada\appdata\local\plan.txt",
            r"C:\ProgramData\Microsoft\Windows\Start Menu\Plan.lnk",
            r"C:\Users\Bob\plan.txt",
            r"C:\Users\Adam\plan.txt",
            r"C:\Users\Public\plan.txt",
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
        arrange(&mut v, "plan");
        assert_eq!(paths(&v), [r"C:\a\Plan.txt", r"C:\a\plan", r"C:\a\planner.txt", r"C:\a\plans old.txt", r"C:\a\my plan.txt", r"C:\a\xplanx.txt", r"C:\node_modules\a\plan.js"]);
        let mut v = hits(&[r"C:\a\plan of the harbour.txt", r"C:\a\Harbour  plan.txt", r"C:\a\harbour plan.txt"]);
        arrange(&mut v, "harbour plan");
        assert_eq!(v[0].name, "harbour plan.txt");
        let mut v = hits(&[r"C:\a\zresume.txt", r"C:\a\Résumé.txt"]);
        arrange(&mut v, "resume");
        assert_eq!(v[0].name, "Résumé.txt");
        let mut v = hits(&[r"C:\a\x.git", r"C:\a\.git"]);
        arrange(&mut v, ".git");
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
        /// Something else is typed after so many questions.
        typed: Option<usize>,
    }
    impl Ask for Fake {
        fn everything(&mut self, own: bool) -> Option<Result<Vec<Hit>, Why>> {
            self.asked.push(format!("everything {own}"));
            if self.absent {
                return None;
            }
            Some(self.everything.map_or(Ok(if own { self.mine.clone() } else { self.other.clone() }), Err))
        }
        fn windows(&mut self, own: bool, how: How, max: usize) -> Vec<Hit> {
            self.asked.push(format!("windows {own} {how:?}"));
            let v = if how == How::Starts { &self.starts } else { &self.anywhere };
            v.iter().filter(|h| h.path.starts_with(r"C:\Users\Ada\") == own).take(max).cloned().collect()
        }
        fn current(&self) -> bool {
            self.typed.is_none_or(|n| self.asked.len() < n)
        }
        fn show(&mut self, found: &[Hit]) {
            self.shown.push(found.to_vec());
        }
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
        assert_eq!(f.asked, ["windows true Starts", "windows true Anywhere", "windows false Starts", "windows false Anywhere"]);
        assert_eq!(f.shown.iter().map(Vec::len).collect::<Vec<_>>(), [3, 5]);
        assert_eq!(f.shown[0], f.shown[1][..3]);
    }
    #[test]
    fn own_files_come_before_those_from_elsewhere() {
        let mut f = Fake { mine: hits(&[r"C:\Users\Ada\my big plan.txt"]), other: hits(&[r"D:\plan"]), ..Default::default() };
        assert_eq!(find(&mut f, &places(), "plan", true), None);
        assert_eq!(f.asked, ["everything true", "everything false"]);
        assert_eq!(paths(f.shown.last().unwrap()), [r"C:\Users\Ada\my big plan.txt", r"D:\plan"]);
    }
    #[test]
    fn enough_is_enough() {
        let mut f = Fake { mine: mine(30, "plan"), other: hits(&[r"D:\plan"]), ..Default::default() };
        find(&mut f, &places(), "plan", true);
        assert_eq!((f.asked.len(), f.shown.len(), f.shown[0].len()), (1, 1, MAX));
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
            assert_eq!(f.asked, ["everything true", "windows true Starts", "windows true Anywhere", "everything false"]);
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
    }
    #[test]
    fn the_same_file_is_there_once() {
        let mut f = Fake { starts: hits(&[r"C:\Users\Ada\Plan.txt"]), anywhere: hits(&[r"c:\users\ada\PLAN.txt", r"C:\Users\Ada\plan.txt"]), ..Default::default() };
        find(&mut f, &places(), "plan", false);
        assert_eq!(f.shown.last().unwrap().len(), 1);
    }
    #[test]
    fn after_a_failure_it_has_a_minute_of_rest() {
        let t = Instant::now();
        assert!(!rests(None, t));
        assert!(rests(Some(t), t) && rests(Some(t), t + Duration::from_secs(59)) && !rests(Some(t), t + Duration::from_secs(60)));
    }
}
