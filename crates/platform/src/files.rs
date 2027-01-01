//! Finding files through the index Windows already keeps, or through Everything while that runs. Nothing is indexed here.
use crate::everything;
use smooth_core::files::{self as core, Ask, Disk, How, Places};
pub use smooth_core::files::{Finder, Hit, Why};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Storage::Search::*;
use windows::Storage::*;

/// When Everything was of no help the last time.
static FAILED: Mutex<Option<Instant>> = Mutex::new(None);

/// How long a question to the index that nobody needs any more may take to end, before the next one is asked all the same.
const PATIENCE: Duration = Duration::from_secs(30);

/// Files and folders whose name contains every word of `query`, the user's own first. `show` gets all there are whenever there are more, as long
/// as it is still the `current` question.
pub fn search(query: &str, with_everything: bool, current: impl Fn() -> bool, show: impl FnMut(Vec<Hit>)) {
    let (words, Some(places)) = (core::words(query), places()) else { return };
    let rests = core::rests(*FAILED.lock().unwrap(), Instant::now());
    let mut ask = Asks { words, places: places.clone(), current, show };
    if core::find(&mut ask, &places, query, with_everything && !rests).is_some() {
        *FAILED.lock().unwrap() = Some(Instant::now());
    }
}
/// Who would be asked now.
pub fn finder(with_everything: bool) -> Finder {
    let found = if with_everything { everything::state(everything::WINDOW) } else { None };
    match found {
        Some(Ok(version)) => {
            // It works again.
            *FAILED.lock().unwrap() = None;
            Finder::Everything(version)
        }
        Some(Err(why)) => Finder::Windows(Some(why)),
        None => Finder::Windows(None),
    }
}

fn places() -> Option<Places> {
    let of = |name: &str| std::env::var(name).ok().filter(|h| !h.is_empty());
    Some(Places::new(&of("USERPROFILE")?, &crate::util::own_folders(), &of("SystemRoot").unwrap_or_default(), crate::stats::fixed()))
}
struct Asks<C, S> {
    words: Vec<String>,
    places: Places,
    current: C,
    show: S,
}
impl<C: Fn() -> bool, S: FnMut(Vec<Hit>)> Ask for Asks<C, S> {
    fn everything(&mut self, own: bool, exact: bool) -> Option<std::result::Result<Vec<Hit>, Why>> {
        everything::find(everything::WINDOW, &self.places.question(&self.words, own, exact), &self.current)
    }
    fn windows(&mut self, own: bool, how: How, max: usize) -> Vec<Hit> {
        let Some(names) = names(&self.words, how) else { return vec![] };
        let mine = || [&self.places.home].into_iter().chain(&self.places.known);
        let (dirs, filter, seen) = if own {
            (mine().cloned().collect::<Vec<_>>(), names, vec![])
        } else {
            let (not, seen) = without(mine());
            // A disk it does not index has nothing to say, and says so at once.
            (self.places.disks.iter().map(|d| format!("{d}:\\")).collect(), names + &not, seen)
        };
        let mut out = vec![];
        for dir in dirs {
            if out.len() < max && (self.current)() {
                out.extend(find(&dir, &filter, max - out.len(), &self.current).unwrap_or_default());
                out.retain(|h| !seen.iter().any(|d| h.path.to_lowercase().starts_with(d)));
            }
        }
        out
    }
    fn disk(&mut self, path: &str) -> Disk {
        follow(path, &self.places.disks)
    }
    fn current(&self) -> bool {
        (self.current)()
    }
    fn show(&mut self, found: &[Hit]) {
        (self.show)(found.to_vec());
    }
}

/// The question to the index, about every word. `None` if nothing is left of them.
fn names(words: &[String], how: How) -> Option<String> {
    let words: Vec<String> = words.iter().map(|w| w.replace(['(', ')'], "")).filter(|w| !w.is_empty()).collect();
    let name = words.join(" ");
    let all: Vec<String> = match how {
        _ if words.is_empty() => return None,
        How::Exact if core::quick_by_letters(&name) => vec![format!("(System.FileName:=\"{name}\" OR System.FileName:~<\"{name}.\")")],
        How::Exact => vec![format!("System.FileName:$=\"{name}\"")],
        // For those with a digit the index only ever gets the quick question. It also finds what follows a sign.
        _ => words.iter().map(|w| format!("System.FileName:{}\"{w}\"", if how == How::Anywhere && core::quick_by_letters(w) { "~=" } else { "$<" })).collect(),
    };
    Some(all.join(" AND "))
}
/// What keeps the folders of the user out of a question, and those it says nothing about, because a digit in them could take the index just as long.
fn without<'a>(dirs: impl Iterator<Item = &'a String>) -> (String, Vec<String>) {
    let (quick, slow): (Vec<_>, Vec<_>) = dirs.map(|d| format!("{d}\\")).partition(|d| core::quick_by_letters(d));
    (quick.iter().map(|d| format!(" AND NOT System.ItemPathDisplay:~<\"{d}\"")).collect(), slow.iter().map(|d| d.to_lowercase()).collect())
}
/// Where a path really leads. Every link on the way is read and not followed, so that no other computer is asked for anything.
fn follow(path: &str, disks: &[char]) -> Disk {
    let near = |p: &str| p.is_char_boundary(1) && p[1..].starts_with(":\\") && disks.iter().any(|d| p.starts_with(|c: char| c.eq_ignore_ascii_case(d)));
    let parts = |p: &str| p.split('\\').filter(|p| !p.is_empty() && *p != ".").rev().map(String::from).collect::<Vec<_>>();
    if !near(path) {
        return Disk::Silent;
    }
    let (mut at, mut todo, mut folder, mut links) = (path[..3].to_string(), parts(&path[3..]), true, 0);
    if todo.is_empty() && !std::path::Path::new(&at).is_dir() {
        return Disk::Gone;
    }
    while let Some(p) = todo.pop() {
        let up = at.len();
        if p == ".." {
            at.truncate(at.rfind('\\').unwrap_or(0).max(3));
            continue;
        }
        if !at.ends_with('\\') {
            at.push('\\');
        }
        at += &p;
        let m = match std::fs::symlink_metadata(&at) {
            Ok(m) => m,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory | std::io::ErrorKind::InvalidFilename) => return Disk::Gone,
            Err(_) => return Disk::Silent,
        };
        folder = m.is_dir();
        let Some(to) = m.is_symlink().then(|| std::fs::read_link(&at).ok()).flatten() else { continue };
        let to = to.to_string_lossy();
        let to = to.strip_prefix(r"\\?\").unwrap_or(&to);
        // A disk that is shown as a folder.
        if to.starts_with("Volume{") {
            folder = true;
            continue;
        }
        links += 1;
        at.truncate(up);
        match to {
            _ if links > 20 => return Disk::Silent,
            _ if near(to) => {
                at = to[..3].into();
                todo.extend(parts(&to[3..]));
            }
            _ if to.starts_with(r"\\") || to.contains(':') => return Disk::Silent,
            _ => {
                if to.starts_with('\\') {
                    at.truncate(3);
                }
                todo.extend(parts(to));
            }
        }
        folder = true;
    }
    Disk::There { real: at, folder }
}
/// Wait for Windows as long as somebody wants to know. Nothing else is asked until it has stopped, or it would be busy with all of them.
fn wait<T: windows::core::RuntimeType>(op: windows_future::IAsyncOperation<T>, current: &dyn Fn() -> bool) -> Result<T> {
    let mut left: Option<Instant> = None;
    while op.Status()? == windows_future::AsyncStatus::Started {
        if left.is_none() && !current() {
            op.Cancel()?;
            left = Some(Instant::now());
        }
        if left.is_some_and(|t| t.elapsed() > PATIENCE) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    op.GetResults()
}
fn find(dir: &str, filter: &str, max: usize, current: &dyn Fn() -> bool) -> Result<Vec<Hit>> {
    let o = QueryOptions::new()?;
    o.SetFolderDepth(FolderDepth::Deep)?;
    o.SetIndexerOption(IndexerOption::OnlyUseIndexer)?;
    o.SetUserSearchFilter(&HSTRING::from(filter))?;
    let sort = o.SortOrder()?;
    sort.Clear()?;
    sort.Append(&SortEntry { PropertyName: h!("System.DateModified").clone(), AscendingOrder: false })?;
    let dir = wait(StorageFolder::GetFolderFromPathAsync(&HSTRING::from(dir))?, current)?;
    let items = wait(dir.CreateItemQueryWithOptions(&o)?.GetItemsAsync(0, max as u32)?, current)?;
    Ok(items.into_iter().filter_map(|i| Some(Hit { name: i.Name().ok()?.to_string(), path: i.Path().ok()?.to_string(), folder: i.IsOfType(StorageItemTypes::Folder).unwrap_or(false) })).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_to_windows() {
        let w = core::words("harbour (plan)");
        let q = |w: &[String], how| names(w, how).unwrap();
        assert_eq!(q(&w, How::Starts), r#"System.FileName:$<"harbour" AND System.FileName:$<"plan""#);
        assert_eq!(q(&w[..1], How::Anywhere), r#"System.FileName:~="harbour""#);
        assert_eq!(q(&w, How::Exact), r#"(System.FileName:="harbour plan" OR System.FileName:~<"harbour plan.")"#);
        assert_eq!(names(&core::words("( )"), How::Starts), None);
    }
    #[test]
    fn a_word_with_a_digit_only_gets_the_quick_question() {
        let w = core::words("harbour 2027");
        assert_eq!(names(&w, How::Anywhere).unwrap(), r#"System.FileName:~="harbour" AND System.FileName:$<"2027""#);
        for how in [How::Exact, How::Starts, How::Anywhere] {
            for part in names(&w, how).unwrap().split(" AND ").filter(|p| p.contains(char::is_numeric)) {
                assert!(part.contains(":$"), "{part}");
            }
        }
        let dirs = [r"C:\Users\Ada".to_string(), r"D:\Ada 2".to_string()];
        assert_eq!(without(dirs.iter()), (r#" AND NOT System.ItemPathDisplay:~<"C:\Users\Ada\""#.to_string(), vec![r"d:\ada 2\".to_string()]));
    }
    /// A junction needs no rights, unlike other links.
    #[test]
    fn a_path_is_followed_without_asking_anybody() {
        let dir = std::env::temp_dir().join(format!("smooth-follow-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("real")).unwrap();
        std::fs::write(dir.join("real").join("a.txt"), "").unwrap();
        let (cmd, way) = (crate::util::system("cmd.exe"), dir.join("way"));
        let made = std::process::Command::new(cmd).args(["/c", "mklink", "/J"]).arg(&way).arg(dir.join("real")).stdout(std::process::Stdio::null()).status().unwrap();
        assert!(made.success());
        let is = |p: std::path::PathBuf| follow(&p.to_string_lossy(), &['a', 'B', 'C', 'D', 'E', 'F', 'G']);
        let there = |p: std::path::PathBuf| match is(p) {
            Disk::There { real, folder } => (real, folder),
            _ => panic!(),
        };
        let real = there(dir.join("real").join("a.txt"));
        assert!(!real.1 && real.0.ends_with(r"real\a.txt"));
        assert!(there(way.join("a.txt")) == real && there(way.clone()) == there(dir.join("real")) && there(way.clone()).1);
        assert!(is(dir.join("none").join("a")) == Disk::Gone && is(dir.join("real").join("a.txt").join("b")) == Disk::Gone);
        assert_eq!(follow(&way.to_string_lossy(), &[]), Disk::Silent, "not one of the disks here");
        assert_eq!(follow(r"\\srv\plan.txt", &['C']), Disk::Silent);
        std::fs::remove_dir(&way).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn what_nobody_wants_is_called_off() {
        let op = |ms| {
            windows_future::IAsyncOperation::spawn(move || {
                std::thread::sleep(Duration::from_millis(ms));
                Ok(7)
            })
        };
        assert_eq!(wait(op(30), &|| true).unwrap(), 7);
        // One that does not listen is waited for, so that there is never a second one beside it.
        let t = Instant::now();
        let _ = wait(op(200), &|| false);
        assert!(t.elapsed() >= Duration::from_millis(150));
    }
}
