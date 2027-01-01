//! What starts with Windows, and the switches Task Manager has for it.
//!
//! An entry is never changed or taken away. Whether it starts is written next to it, in 12 bytes that Microsoft does not document: the
//! first one is even for on and odd for off, and the last eight are the time it was switched off. Without them it starts.
use crate::debloat::No;
use crate::{buttons, removal};
use serde::{Deserialize, Serialize};

/// Where an entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Place {
    /// The list of this user.
    Run,
    /// The Startup folder of this user.
    Folder,
    /// The lists and the folder for everybody on this computer.
    AllRun,
    AllRun32,
    AllFolder,
}
impl Place {
    pub const ALL: [Place; 5] = [Place::Run, Place::Folder, Place::AllRun, Place::AllRun32, Place::AllFolder];
    /// Whether it is the user's own. For the rest an administrator is asked.
    pub fn mine(self) -> bool {
        matches!(self, Place::Run | Place::Folder)
    }
    /// What the helper calls those it may change.
    fn word(self) -> Option<&'static str> {
        match self {
            Place::AllRun => Some("run"),
            Place::AllRun32 => Some("run32"),
            Place::AllFolder => Some("folder"),
            Place::Run | Place::Folder => None,
        }
    }
}

/// An entry: where it is, and the name it has there.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Key {
    pub place: Place,
    pub name: String,
}
impl Key {
    pub fn new(place: Place, name: &str) -> Key {
        Key { place, name: name.into() }
    }
    /// Windows does not tell capital letters from small ones here.
    pub fn is(&self, o: &Key) -> bool {
        self.place == o.place && self.name.to_lowercase() == o.name.to_lowercase()
    }
}

/// What is written next to an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kept {
    Nothing,
    Bytes([u8; 12]),
    /// Something nobody can make sense of.
    Odd,
}
impl Kept {
    /// `binary`: whether it is of the kind it should be.
    pub fn read(binary: bool, b: &[u8]) -> Kept {
        b.try_into().ok().filter(|_| binary).map_or(Kept::Odd, Kept::Bytes)
    }
    /// How it is written. `now` is a file time.
    pub fn new(on: bool, now: u64) -> Kept {
        let mut b = [0; 12];
        b[0] = 2;
        if !on {
            b[0] = 3;
            b[4..].copy_from_slice(&now.to_le_bytes());
        }
        Kept::Bytes(b)
    }
    /// Whether the entry starts; `None` if that cannot be told.
    pub fn on(self) -> Option<bool> {
        match self {
            Kept::Nothing => Some(true),
            Kept::Bytes(b) => Some(b[0] & 1 == 0),
            Kept::Odd => None,
        }
    }
    /// Whether it is one that [`Kept::new`] makes.
    fn ours(self) -> bool {
        match self {
            Kept::Bytes(b) => b[1..4] == [0; 3] && (b[0] == 3 || b[0] == 2 && b[4..] == [0; 8]),
            _ => false,
        }
    }
    fn word(self) -> String {
        match self {
            Kept::Bytes(b) => b.iter().map(|b| format!("{b:02x}")).collect(),
            _ => "none".into(),
        }
    }
    fn named(s: &str) -> Option<Kept> {
        if s == "none" {
            return Some(Kept::Nothing);
        }
        let mut b = [0; 12];
        (s.len() == 24 && hex(s)).then_some(())?;
        for (i, b) in b.iter_mut().enumerate() {
            *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
        }
        Some(Kept::Bytes(b))
    }
}
fn hex(s: &str) -> bool {
    s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Where the switches are. In the tests that is a list in memory.
pub trait Store {
    fn get(&self, k: &Key) -> Result<Kept, String>;
    fn set(&mut self, k: &Key, b: &[u8; 12]) -> Result<(), String>;
    fn remove(&mut self, k: &Key) -> Result<(), String>;
}
fn put(s: &mut impl Store, k: &Key, v: Kept) -> Result<(), Trouble> {
    let done = match v {
        Kept::Bytes(b) => s.set(k, &b),
        Kept::Nothing => s.remove(k),
        Kept::Odd => return Err(Trouble::Odd),
    };
    done.map_err(Trouble::Refused)?;
    // Something that watches over these switches may have put it back at once.
    if s.get(k).map_err(Trouble::Refused)? == v {
        Ok(())
    } else {
        Err(Trouble::Refused(String::new()))
    }
}

/// Reads from another one, and keeps what is changed to itself. For automatic checks.
pub struct Pretend<'a, S> {
    pub under: S,
    pub over: &'a mut Vec<(Key, Kept)>,
}
impl<S> Pretend<'_, S> {
    fn put(&mut self, k: &Key, v: Kept) -> Result<(), String> {
        self.over.retain(|o| !o.0.is(k));
        self.over.push((k.clone(), v));
        Ok(())
    }
}
impl<S: Store> Store for Pretend<'_, S> {
    fn get(&self, k: &Key) -> Result<Kept, String> {
        self.over.iter().find(|o| o.0.is(k)).map_or_else(|| self.under.get(k), |o| Ok(o.1))
    }
    fn set(&mut self, k: &Key, b: &[u8; 12]) -> Result<(), String> {
        self.put(k, Kept::Bytes(*b))
    }
    fn remove(&mut self, k: &Key) -> Result<(), String> {
        self.put(k, Kept::Nothing)
    }
}

/// A switch for everybody on this computer that is to be changed, and what it has to be before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub key: Key,
    pub from: Kept,
    pub to: Kept,
    /// What was remembered of it until now.
    old: Option<Was>,
}
/// Somebody who can be asked for what needs an administrator.
pub trait Ask: Store {
    fn ask(&mut self, all: &[Change]) -> Result<(), No>;
}
impl<S: Store> Ask for Pretend<'_, S> {
    fn ask(&mut self, all: &[Change]) -> Result<(), No> {
        for c in all.iter().filter(|c| self.get(&c.key) == Ok(c.from)).collect::<Vec<_>>() {
            let _ = self.put(&c.key, c.to);
        }
        Ok(())
    }
}

/// The same as the helper hears of it. `mark`: the sum of the name, as the name itself could be anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    place: Place,
    mark: String,
    from: Kept,
    to: Kept,
}
/// More than fits into a command line is not asked for at once.
pub const AT_ONCE: usize = 100;
/// The sum of a name. Windows does not tell capital letters from small ones.
fn mark(name: &str, sum: &impl Fn(&[u8]) -> String) -> String {
    sum(name.to_lowercase().as_bytes())
}
/// The order for the helper, as one word. `sum` is SHA-256 in hexadecimal letters.
pub fn order(all: &[Change], sum: impl Fn(&[u8]) -> String) -> String {
    let one = |c: &Change| Some(format!("{}:{}:{}:{}", c.key.place.word()?, mark(&c.key.name, &sum), c.from.word(), c.to.word()));
    all.iter().filter_map(one).collect::<Vec<_>>().join(",")
}
/// The order as the helper reads it. All of it makes sense, or nothing of it counts.
pub fn ordered(s: &str) -> Option<Vec<Order>> {
    let mut out: Vec<Order> = vec![];
    for part in s.split(',') {
        let p: Vec<&str> = part.split(':').collect();
        let [place, mark, from, to] = p[..] else { return None };
        let place = Place::ALL.into_iter().find(|p| p.word() == Some(place))?;
        let (from, to) = (Kept::named(from)?, Kept::named(to)?);
        // On or off is all it can do: to what Smooth writes, or back from there.
        let fine = from.on() != to.on() && (from.ours() || to.ours());
        if !fine || mark.len() != 64 || !hex(mark) || out.len() == AT_ONCE || out.iter().any(|o| o.place == place && o.mark == mark) {
            return None;
        }
        out.push(Order { place, mark: mark.into(), from, to });
    }
    Some(out)
}
/// What the helper does: if there is such an entry in the lists of Windows and its switch still is what it was, it is changed. `there` is what the
/// helper has found itself.
pub fn carry(s: &mut impl Store, there: &[Key], sum: impl Fn(&[u8]) -> String, o: &Order) -> Result<(), Trouble> {
    let mut all = there.iter().filter(|k| !k.place.mine() && k.place == o.place && mark(&k.name, &sum) == o.mark);
    let (Some(k), None) = (all.next(), all.next()) else { return Err(Trouble::NotMine) };
    if s.get(k).map_err(Trouble::Refused)? != o.from {
        return Err(Trouble::Elsewhere);
    }
    put(s, k, o.to)
}

/// What is wanted of an entry for everybody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Be(bool),
    Back,
}
/// What has to be changed for that. What the entries were is in `undo` afterwards, which has to be written down before anybody is asked.
pub fn plan(s: &impl Store, undo: &mut Undo, there: &[Key], want: &[(Key, Wish)], now: u64) -> (Vec<Change>, Vec<(Key, Trouble)>) {
    let (mut todo, mut bad) = (vec![], vec![]);
    for (k, w) in want {
        match one(s, undo, there, k, *w, now) {
            Ok(c) => todo.extend(c),
            Err(e) => bad.push((k.clone(), e)),
        }
    }
    (todo, bad)
}
fn one(s: &impl Store, undo: &mut Undo, there: &[Key], k: &Key, w: Wish, now: u64) -> Result<Option<Change>, Trouble> {
    let key = there.iter().find(|t| t.is(k) && !t.place.mine()).ok_or(Trouble::NotMine)?.clone();
    let from = s.get(&key).map_err(Trouble::Refused)?;
    let old = undo.of(&key).cloned();
    let home = old.as_ref().filter(|o| o.left == from).map(|o| o.was);
    let to = match (w, home) {
        (Wish::Back, Some(was)) => was,
        (Wish::Back, None) if old.as_ref().is_some_and(|o| o.was != from) => return Err(Trouble::Elsewhere),
        (Wish::Back, None) => return Ok(None),
        (Wish::Be(_), _) if from.on().is_none() => return Err(Trouble::Odd),
        (Wish::Be(on), _) if from.on() == Some(on) => return Ok(None),
        // Switching it back is the same as taking it back.
        (Wish::Be(on), Some(was)) if was.on() == Some(on) => was,
        (Wish::Be(on), _) => {
            let left = Kept::new(on, now);
            undo.drop(&key);
            undo.0.push(Was { key: key.clone(), was: from, left });
            left
        }
    };
    Ok(Some(Change { key, from, to, old }))
}
/// What has become of it. Only what is there now counts, and not what anybody says about it.
pub fn settle(s: &impl Store, undo: &mut Undo, todo: &[Change], said: Result<(), No>) -> Vec<(Key, Trouble)> {
    let mut bad = vec![];
    for c in todo {
        let is = s.get(&c.key);
        if is == Ok(c.from) {
            // Nothing came of it, so nothing is remembered of it.
            undo.drop(&c.key);
            undo.0.extend(c.old.clone());
        } else if undo.of(&c.key).is_some_and(|w| is == Ok(w.was)) {
            undo.drop(&c.key);
        }
        if is == Ok(c.to) {
            continue;
        }
        bad.extend(match &said {
            // Saying no is an answer and no mistake.
            Err(No::Declined) => None,
            Err(No::Failed(e)) => Some((c.key.clone(), Trouble::Refused(e.clone()))),
            Ok(()) if is == Ok(c.from) => Some((c.key.clone(), Trouble::Refused(String::new()))),
            Ok(()) => Some((c.key.clone(), is.err().map_or(Trouble::Elsewhere, Trouble::Refused))),
        });
    }
    bad
}

/// Why a switch is as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// It is somebody else's, or no longer there.
    NotMine,
    Odd,
    /// What it was could not be written down, so nothing was changed.
    Unsaved(String),
    /// Windows did not do it, and what it says about that.
    Refused(String),
    /// Somebody else has switched it in the meantime.
    Elsewhere,
}

/// What an entry was before it was switched here, and what was written then.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Was {
    key: Key,
    was: Kept,
    left: Kept,
}
/// Everything that was switched here and can be put back.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Undo(Vec<Was>);

/// More entries than anybody has.
const MOST: usize = 1000;

impl Undo {
    /// It comes from a file, and is believed no more than a stranger would be.
    pub fn checked(self) -> Undo {
        let mut out: Vec<Was> = vec![];
        for w in self.0 {
            let fine = !w.key.name.is_empty() && !w.key.name.contains('\0') && (!matches!(w.key.place, Place::Folder | Place::AllFolder) || !w.key.name.contains(['\\', '/']));
            let known = |k: Kept| k != Kept::Odd;
            if fine && known(w.was) && known(w.left) && out.len() < MOST && !out.iter().any(|o| o.key.is(&w.key)) {
                out.push(w);
            }
        }
        Undo(out)
    }
    fn of(&self, k: &Key) -> Option<&Was> {
        self.0.iter().find(|w| w.key.is(k))
    }
    fn drop(&mut self, k: &Key) {
        self.0.retain(|w| !w.key.is(k));
    }
    /// What there is to put back at an entry that is like this by now.
    pub fn at(&self, k: &Key, now: Kept) -> Back {
        match self.of(k) {
            None => Back::No,
            Some(w) if w.was == now => Back::No,
            Some(w) if w.left == now => Back::Yes,
            Some(_) => Back::Overtaken,
        }
    }
    /// Those for everybody that something can be put back at, as far as is known here.
    pub fn common(&self) -> Vec<Key> {
        self.keys().into_iter().filter(|k| !k.place.mine()).collect()
    }
    fn keys(&self) -> Vec<Key> {
        self.0.iter().map(|w| w.key.clone()).collect()
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Back {
    #[default]
    No,
    Yes,
    /// Somebody else has switched it since.
    Overtaken,
}

/// Switch an entry. `keep` writes down what it was, and comes first.
pub fn switch(s: &mut impl Store, undo: &mut Undo, keep: &mut dyn FnMut(&Undo) -> Result<(), String>, there: &[Key], k: &Key, on: bool, now: u64) -> Result<(), Trouble> {
    let k = mine(there, k)?;
    let is = s.get(k).map_err(Trouble::Refused)?;
    match is.on() {
        None => return Err(Trouble::Odd),
        Some(b) if b == on => return Ok(()),
        _ => {}
    }
    let before = undo.of(k).filter(|w| w.left == is).map(|w| w.was);
    if before.is_some_and(|b| b.on() == Some(on)) {
        // Switching it back is the same as taking it back.
        return back(s, undo, keep, there, k);
    }
    let left = Kept::new(on, now);
    let old = undo.clone();
    undo.drop(k);
    undo.0.push(Was { key: k.clone(), was: before.unwrap_or(is), left });
    if let Err(e) = keep(undo) {
        *undo = old;
        return Err(Trouble::Unsaved(e));
    }
    put(s, k, left).inspect_err(|_| {
        // If nothing came of it, there is nothing to put back either.
        if s.get(k) == Ok(is) {
            *undo = old;
            let _ = keep(undo);
        }
    })
}
/// Put an entry back to what it was before it was switched here.
pub fn back(s: &mut impl Store, undo: &mut Undo, keep: &mut dyn FnMut(&Undo) -> Result<(), String>, there: &[Key], k: &Key) -> Result<(), Trouble> {
    let k = mine(there, k)?;
    let Some(w) = undo.of(k).cloned() else { return Ok(()) };
    let is = s.get(k).map_err(Trouble::Refused)?;
    if is != w.was {
        if is != w.left {
            return Err(Trouble::Elsewhere);
        }
        put(s, k, w.was)?;
    }
    undo.drop(k);
    // It is back. If that cannot be written down, it is seen the next time.
    let _ = keep(undo);
    Ok(())
}
/// Put everything back that can be. Says what could not.
pub fn all_back(s: &mut impl Store, undo: &mut Undo, keep: &mut dyn FnMut(&Undo) -> Result<(), String>, there: &[Key]) -> Vec<(Key, Trouble)> {
    let keys: Vec<Key> = undo.keys().into_iter().filter(|k| k.place.mine() && there.iter().any(|t| t.is(k))).collect();
    keys.into_iter().filter_map(|k| back(s, undo, keep, there, &k).err().map(|e| (k, e))).collect()
}
/// The entry as it is called in the list, if it is there and the user's own.
fn mine<'a>(there: &'a [Key], k: &Key) -> Result<&'a Key, Trouble> {
    there.iter().find(|t| t.is(k)).filter(|t| t.place.mine()).ok_or(Trouble::NotMine)
}

/// What a program takes right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Now {
    /// Nobody can tell.
    #[default]
    Unknown,
    Stopped,
    Takes(u64),
}
/// One line of the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub key: Option<Key>,
    /// What people call it.
    pub name: String,
    pub path: String,
    /// `None`: the switch is none that can be read.
    pub on: Option<bool>,
    pub now: Now,
    /// The file is no longer there.
    pub gone: bool,
    /// It is on another computer, and nobody has asked there.
    pub far: bool,
    pub back: Back,
}
impl Entry {
    pub fn place(&self) -> Option<Place> {
        self.key.as_ref().map(|k| k.place)
    }
    pub fn mine(&self) -> bool {
        self.place().is_some_and(Place::mine)
    }
}
/// Two entries of one name can be told apart, and they are in the order of the alphabet, the user's own first.
pub fn arrange(all: &mut [Entry]) {
    let names: Vec<String> = all.iter().map(|e| e.name.to_lowercase()).collect();
    for (i, e) in all.iter_mut().enumerate() {
        let twin = names.iter().enumerate().any(|(j, n)| j != i && *n == names[i]);
        if let Some(k) = e.key.as_ref().filter(|_| twin) {
            let own = plain(k);
            if own.to_lowercase() != names[i] {
                e.name = format!("{} ({own})", e.name);
            }
        }
    }
    all.sort_by_cached_key(|e| (!e.mine(), crate::search::folded(&e.name), e.key.as_ref().map(|k| k.name.clone())));
}
/// The name of an entry without the ending of a file.
pub fn plain(k: &Key) -> &str {
    let file = matches!(k.place, Place::Folder | Place::AllFolder);
    k.name.rsplit_once('.').filter(|n| file && !n.0.is_empty()).map_or(&k.name, |n| n.0)
}
/// Whether something in a Startup folder is an entry.
pub fn counts(file: &str) -> bool {
    !file.eq_ignore_ascii_case("desktop.ini")
}

/// The program in a command line; `None` if it starts nothing.
pub fn program(line: &str, var: impl Fn(&str) -> Option<String>, there: impl Fn(&str) -> bool) -> Option<String> {
    let exe = removal::split(&buttons::expand(line, var), there).0;
    Some(exe.trim().to_string()).filter(|e| !e.is_empty())
}
/// On another computer. Even asking whether it is there would sign in there.
pub fn far(path: &str) -> bool {
    path.starts_with(r"\\") || path.starts_with("//")
}
fn file(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}
/// Whether all sorts of things run in it. What all of them take says nothing about this one.
pub fn hosts(path: &str) -> bool {
    const ALL: [&str; 20] = [
        "rundll32",
        "cmd",
        "powershell",
        "pwsh",
        "wscript",
        "cscript",
        "mshta",
        "conhost",
        "explorer",
        "svchost",
        "regsvr32",
        "msiexec",
        "java",
        "javaw",
        "python",
        "pythonw",
        "node",
        "wt",
        "wsl",
        "dllhost",
    ];
    let name = file(path).to_lowercase();
    ALL.contains(&name.strip_suffix(".exe").unwrap_or(&name))
}

/// A program that is running. `path` is empty and `memory` is `None` where Windows does not say.
#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    pub file: String,
    pub path: String,
    pub memory: Option<u64>,
}
/// The package behind the link of a Store app, `…\WindowsApps\Name_publisher\app.exe`.
fn package(path: &str) -> Option<(&str, &str)> {
    let mut parts = path.rsplit('\\').skip(1);
    let (folder, above) = (parts.next()?, parts.next()?);
    above.eq_ignore_ascii_case("WindowsApps").then(|| folder.split_once('_')).flatten().filter(|p| !p.1.contains('_'))
}
/// Whether a program runs from the file of an entry. Those of the Store do from `…\WindowsApps\Name_1.2_x64__publisher\…`.
fn runs(exe: &str, r: &Running) -> bool {
    if r.path.to_lowercase() == exe.to_lowercase() {
        return true;
    }
    let Some((name, publisher)) = package(exe) else { return false };
    let of = |folder: &str| folder.split_once('_').zip(folder.rsplit_once("__")).is_some_and(|(a, b)| a.0.eq_ignore_ascii_case(name) && b.1.eq_ignore_ascii_case(publisher));
    file(&r.path).eq_ignore_ascii_case(file(exe)) && r.path.split('\\').any(of)
}
/// What the program of an entry takes, in all its copies.
pub fn now(exe: &str, all: &[Running]) -> Now {
    // A script or a document is opened by some other program.
    if !exe.to_lowercase().ends_with(".exe") || far(exe) || hosts(exe) {
        return Now::Unknown;
    }
    // A link of a Store app that does not name its package could lead anywhere.
    let blind = exe.to_lowercase().contains(r"\microsoft\windowsapps\") && package(exe).is_none();
    let maybe = |r: &&Running| (r.path.is_empty() || blind) && r.file.eq_ignore_ascii_case(file(exe));
    if all.iter().find(maybe).is_some() {
        return Now::Unknown;
    }
    let mut sum = None;
    for r in all.iter().filter(|r| runs(exe, r)) {
        let Some(m) = r.memory else { return Now::Unknown };
        sum = Some(sum.unwrap_or(0) + m);
    }
    match sum {
        Some(m) => Now::Takes(m),
        None if blind => Now::Unknown,
        None => Now::Stopped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A registry in memory.
    #[derive(Default)]
    struct Fake {
        all: Vec<(Key, Kept)>,
        refuses: bool,
        /// Something puts it back at once.
        guarded: bool,
        writes: Cell<usize>,
    }
    impl Store for Fake {
        fn get(&self, k: &Key) -> Result<Kept, String> {
            Ok(self.all.iter().find(|a| a.0.is(k)).map_or(Kept::Nothing, |a| a.1))
        }
        fn set(&mut self, k: &Key, b: &[u8; 12]) -> Result<(), String> {
            self.writes.set(self.writes.get() + 1);
            if self.refuses {
                return Err("denied".into());
            }
            if !self.guarded {
                self.all.retain(|a| !a.0.is(k));
                self.all.push((k.clone(), Kept::Bytes(*b)));
            }
            Ok(())
        }
        fn remove(&mut self, k: &Key) -> Result<(), String> {
            self.writes.set(self.writes.get() + 1);
            self.all.retain(|a| !a.0.is(k));
            Ok(())
        }
    }
    fn with(k: &Key, v: Kept) -> Fake {
        Fake { all: vec![(k.clone(), v)], ..Default::default() }
    }
    fn key() -> Key {
        Key::new(Place::Run, "Tide Table")
    }
    fn fine(_: &Undo) -> Result<(), String> {
        Ok(())
    }
    fn bytes(first: u8, rest: u8) -> Kept {
        let mut b = [rest; 12];
        b[0] = first;
        Kept::Bytes(b)
    }

    #[test]
    fn the_first_byte_says_whether_it_starts() {
        for (first, on) in [(2, true), (6, true), (0, true), (3, false), (7, false), (1, false)] {
            assert_eq!(bytes(first, 0).on(), Some(on), "{first}");
        }
        assert_eq!(Kept::Nothing.on(), Some(true));
        // Not binary, too short, too long, empty.
        for (binary, n) in [(false, 12), (true, 4), (true, 13), (true, 0)] {
            assert_eq!(Kept::read(binary, &vec![3; n]), Kept::Odd);
        }
        assert_eq!((Kept::Odd.on(), Kept::read(true, &[3; 12]).on()), (None, Some(false)));
    }
    #[test]
    fn it_is_written_as_task_manager_does() {
        assert_eq!(Kept::new(true, 77), Kept::Bytes([2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert_eq!(Kept::new(false, 0x0102_0304_0506_0708), Kept::Bytes([3, 0, 0, 0, 8, 7, 6, 5, 4, 3, 2, 1]));
    }
    #[test]
    fn off_and_back_leaves_the_very_same() {
        for was in [Kept::Nothing, bytes(2, 0), bytes(6, 9), bytes(3, 4), bytes(7, 1)] {
            let on = was.on().unwrap();
            for by_switch in [true, false] {
                let (k, mut u) = (key(), Undo::default());
                let mut s = if was == Kept::Nothing { Fake::default() } else { with(&k, was) };
                let there = [k.clone()];
                switch(&mut s, &mut u, &mut fine, &there, &k, !on, 5).unwrap();
                assert_eq!((s.get(&k).unwrap().on(), u.at(&k, s.get(&k).unwrap())), (Some(!on), Back::Yes));
                if by_switch {
                    switch(&mut s, &mut u, &mut fine, &there, &k, on, 6).unwrap();
                } else {
                    back(&mut s, &mut u, &mut fine, &there, &k).unwrap();
                }
                assert_eq!((s.get(&k).unwrap(), u), (was, Undo::default()), "{was:?}");
            }
        }
    }
    #[test]
    fn what_it_was_is_written_down_first() {
        let (k, mut u) = (key(), Undo::default());
        let s = std::cell::RefCell::new(Fake::default());
        struct Seen<'a>(&'a std::cell::RefCell<Fake>);
        impl Store for Seen<'_> {
            fn get(&self, k: &Key) -> Result<Kept, String> {
                self.0.borrow().get(k)
            }
            fn set(&mut self, k: &Key, b: &[u8; 12]) -> Result<(), String> {
                self.0.borrow_mut().set(k, b)
            }
            fn remove(&mut self, k: &Key) -> Result<(), String> {
                self.0.borrow_mut().remove(k)
            }
        }
        let mut told = vec![];
        let mut keep = |u: &Undo| {
            told.push((u.0.len(), s.borrow().writes.get()));
            Ok(())
        };
        switch(&mut Seen(&s), &mut u, &mut keep, std::slice::from_ref(&k), &k, false, 5).unwrap();
        assert_eq!(told, [(1, 0)]);
        // Where that cannot be done, nothing is changed.
        let (mut s, mut u) = (Fake::default(), Undo::default());
        let e = switch(&mut s, &mut u, &mut |_: &Undo| Err("full".into()), std::slice::from_ref(&k), &k, false, 5);
        assert_eq!((e, s.writes.get(), u), (Err(Trouble::Unsaved("full".into())), 0, Undo::default()));
    }
    #[test]
    fn what_did_not_work_is_said_and_not_remembered() {
        let k = key();
        for (refuses, guarded) in [(true, false), (false, true)] {
            let (mut s, mut u) = (Fake { refuses, guarded, ..Default::default() }, Undo::default());
            let mut last = None;
            let mut keep = |u: &Undo| {
                last = Some(u.clone());
                Ok(())
            };
            let e = switch(&mut s, &mut u, &mut keep, std::slice::from_ref(&k), &k, false, 5);
            assert!(matches!(e, Err(Trouble::Refused(_))), "{e:?}");
            assert_eq!((u, last), (Undo::default(), Some(Undo::default())));
        }
    }
    #[test]
    fn somebody_else_has_the_last_word() {
        let (k, mut u) = (key(), Undo::default());
        let there = [k.clone()];
        let mut s = Fake::default();
        switch(&mut s, &mut u, &mut fine, &there, &k, false, 5).unwrap();
        // Task Manager switched it on, and off again.
        let theirs = Kept::new(false, 900);
        s.all = vec![(k.clone(), theirs)];
        assert_eq!(u.at(&k, theirs), Back::Overtaken);
        assert_eq!(back(&mut s, &mut u, &mut fine, &there, &k), Err(Trouble::Elsewhere));
        assert_eq!(s.get(&k), Ok(theirs));
        // Switched here once more, it goes back to what they had chosen.
        switch(&mut s, &mut u, &mut fine, &there, &k, true, 950).unwrap();
        back(&mut s, &mut u, &mut fine, &there, &k).unwrap();
        assert_eq!(s.get(&k), Ok(theirs));
        // They have put it back themselves.
        switch(&mut s, &mut u, &mut fine, &there, &k, true, 951).unwrap();
        s.all = vec![(k.clone(), theirs)];
        assert_eq!(u.at(&k, theirs), Back::No);
        let n = s.writes.get();
        back(&mut s, &mut u, &mut fine, &there, &k).unwrap();
        assert_eq!((s.writes.get(), u), (n, Undo::default()));
    }
    #[test]
    fn only_entries_of_the_user_that_are_there() {
        let (mine, all) = (key(), Key::new(Place::AllRun, "Sound Driver"));
        let there = [mine.clone(), all.clone()];
        let (mut s, mut u) = (Fake::default(), Undo::default());
        for k in [&all, &Key::new(Place::Run, "Nobody"), &Key::new(Place::Folder, "Tide Table")] {
            assert_eq!(switch(&mut s, &mut u, &mut fine, &there, k, false, 1), Err(Trouble::NotMine));
            assert_eq!(back(&mut s, &mut u, &mut fine, &there, k), Err(Trouble::NotMine));
        }
        let mut odd = with(&mine, Kept::Odd);
        assert_eq!(switch(&mut odd, &mut u, &mut fine, &there, &mine, false, 1), Err(Trouble::Odd));
        assert_eq!((s.writes.get(), odd.writes.get()), (0, 0));
        // Windows does not tell capital letters apart, and the name stays as it is in the list.
        switch(&mut s, &mut u, &mut fine, &there, &Key::new(Place::Run, "TIDE table"), false, 1).unwrap();
        assert_eq!(s.all[0].0, mine);
    }
    #[test]
    fn a_forged_file_can_do_nothing_else() {
        let was = |place, name: &str, was| Was { key: Key::new(place, name), was, left: Kept::Nothing };
        let forged = Undo(vec![
            was(Place::AllRun, "Sound Driver", bytes(3, 0)),
            was(Place::Run, "", bytes(3, 0)),
            was(Place::Run, "a\0b", bytes(3, 0)),
            was(Place::Folder, r"..\Run\x", bytes(3, 0)),
            was(Place::Run, "Odd", Kept::Odd),
            was(Place::Run, "Nobody", bytes(3, 0)),
            was(Place::Run, "Tide Table", bytes(3, 0)),
            was(Place::Run, "TIDE TABLE", bytes(7, 0)),
        ]);
        let text = serde_json::to_string(&forged).unwrap();
        let mut u = serde_json::from_str::<Undo>(&text).unwrap().checked();
        assert_eq!(u.keys(), [Key::new(Place::AllRun, "Sound Driver"), Key::new(Place::Run, "Nobody"), key()]);
        let mut s = Fake::default();
        assert_eq!(all_back(&mut s, &mut u, &mut fine, &[key()]), []);
        assert_eq!(s.all, [(key(), bytes(3, 0))]);
        // Bytes of another length are no value at all.
        assert!(serde_json::from_str::<Undo>(&text.replace("[3,0,0,0,", "[3,0,0,")).is_err());
        let many = Undo((0..5000).map(|i| was(Place::Run, &i.to_string(), bytes(3, 0))).collect());
        assert_eq!(many.checked().0.len(), MOST);
    }
    #[test]
    fn all_of_them_go_back_but_those_of_others() {
        let all: Vec<Key> = ["A", "B", "C"].map(|n| Key::new(Place::Folder, n)).into();
        let (mut s, mut u) = (Fake::default(), Undo::default());
        for k in &all {
            switch(&mut s, &mut u, &mut fine, &all, k, false, 5).unwrap();
        }
        let theirs = Kept::new(false, 900);
        s.all[1].1 = theirs;
        assert_eq!(all_back(&mut s, &mut u, &mut fine, &all), [(all[1].clone(), Trouble::Elsewhere)]);
        assert_eq!(s.all, [(all[1].clone(), theirs)]);
    }
    #[test]
    fn a_check_changes_nothing_for_real() {
        let (k, mut over, mut u) = (key(), vec![], Undo::default());
        let mut s = Pretend { under: with(&k, bytes(6, 0)), over: &mut over };
        switch(&mut s, &mut u, &mut fine, std::slice::from_ref(&k), &k, false, 5).unwrap();
        assert_eq!((s.get(&k).unwrap().on(), s.under.writes.get()), (Some(false), 0));
        back(&mut s, &mut u, &mut fine, std::slice::from_ref(&k), &k).unwrap();
        assert_eq!((s.get(&k), s.under.writes.get()), (Ok(bytes(6, 0)), 0));
    }
    /// Not the real sum, but as long, and another one for another name.
    fn sum(b: &[u8]) -> String {
        let n = b.iter().fold(7u64, |a, b| a.wrapping_mul(1_000_003) ^ u64::from(*b));
        format!("{n:016x}").repeat(4)
    }
    /// The registry with the helper behind the question of Windows.
    struct Asked {
        fake: Fake,
        says: Option<No>,
        /// What the helper finds.
        there: Vec<Key>,
        asked: usize,
    }
    impl Store for Asked {
        fn get(&self, k: &Key) -> Result<Kept, String> {
            self.fake.get(k)
        }
        fn set(&mut self, _: &Key, _: &[u8; 12]) -> Result<(), String> {
            panic!("only the helper does that")
        }
        fn remove(&mut self, _: &Key) -> Result<(), String> {
            panic!("only the helper does that")
        }
    }
    impl Ask for Asked {
        fn ask(&mut self, all: &[Change]) -> Result<(), No> {
            self.asked += 1;
            if let Some(n) = &self.says {
                return Err(n.clone());
            }
            let all = ordered(&order(all, sum)).expect("an order of our own makes sense");
            all.iter().for_each(|o| drop(carry(&mut self.fake, &self.there, sum, o)));
            Ok(())
        }
    }
    fn common() -> Vec<Key> {
        vec![Key::new(Place::AllRun, "Sound Driver"), Key::new(Place::AllRun32, "Sound Driver"), Key::new(Place::AllFolder, "مرفأ.lnk")]
    }
    fn asked(all: Vec<(Key, Kept)>) -> Asked {
        Asked { fake: Fake { all, ..Default::default() }, says: None, there: common(), asked: 0 }
    }
    fn go(s: &mut Asked, u: &mut Undo, want: &[(Key, Wish)], now: u64) -> Vec<(Key, Trouble)> {
        let (todo, mut bad) = plan(s, u, &[common(), vec![key()]].concat(), want, now);
        if !todo.is_empty() {
            let said = s.ask(&todo);
            bad.extend(settle(s, u, &todo, said));
        }
        // It is the same after a visit to the file.
        *u = serde_json::from_str::<Undo>(&serde_json::to_string(u).unwrap()).unwrap().checked();
        bad
    }
    #[test]
    fn for_everybody_it_goes_through_the_helper_and_back() {
        for was in [Kept::Nothing, bytes(2, 0), bytes(6, 9), bytes(3, 4), bytes(7, 1)] {
            for k in common() {
                for by in [Wish::Back, Wish::Be(was.on().unwrap())] {
                    let mut s = asked(if was == Kept::Nothing { vec![] } else { vec![(k.clone(), was)] });
                    let mut u = Undo::default();
                    assert_eq!(go(&mut s, &mut u, &[(k.clone(), Wish::Be(was.on() == Some(false)))], 5), []);
                    let is = s.get(&k).unwrap();
                    assert_eq!((is.on() != was.on(), u.at(&k, is), u.common()), (true, Back::Yes, vec![k.clone()]));
                    assert!(common().iter().filter(|o| !o.is(&k)).all(|o| s.get(o) == Ok(Kept::Nothing)));
                    assert_eq!(go(&mut s, &mut u, &[(k.clone(), by)], 6), []);
                    assert_eq!((s.get(&k), u, s.asked), (Ok(was), Undo::default(), 2), "{was:?}");
                }
            }
        }
    }
    #[test]
    fn several_need_one_question_and_none_needs_none() {
        let (mut s, mut u) = (asked(vec![]), Undo::default());
        let all = |w| common().into_iter().map(|k| (k, w)).collect::<Vec<_>>();
        assert_eq!((go(&mut s, &mut u, &all(Wish::Be(true)), 5), s.asked), (vec![], 0));
        assert_eq!((go(&mut s, &mut u, &all(Wish::Be(false)), 5), s.asked), (vec![], 1));
        assert_eq!((go(&mut s, &mut u, &all(Wish::Back), 5), s.asked), (vec![], 2));
        assert_eq!((go(&mut s, &mut u, &all(Wish::Back), 5), s.asked, s.fake.all.len()), (vec![], 2, 0));
        // What is the user's own, or not there, never gets that far.
        for k in [key(), Key::new(Place::AllRun, "Nobody"), Key::new(Place::AllFolder, "Sound Driver")] {
            assert_eq!(go(&mut s, &mut u, &[(k.clone(), Wish::Be(false))], 5), [(k, Trouble::NotMine)]);
        }
        let k = &common()[0];
        s.fake.all = vec![(k.clone(), Kept::Odd)];
        assert_eq!(go(&mut s, &mut u, &[(k.clone(), Wish::Be(false))], 5), [(k.clone(), Trouble::Odd)]);
        assert_eq!(s.asked, 2);
    }
    #[test]
    fn a_no_changes_nothing_and_a_failure_is_said() {
        let k = common().remove(0);
        for (says, bad) in [(Some(No::Declined), None), (Some(No::Failed("late".into())), Some(Trouble::Refused("late".into()))), (None, Some(Trouble::Refused(String::new())))] {
            let (mut s, mut u) = (asked(vec![]), Undo::default());
            // Without an answer, the helper does not find it.
            s.there = if says.is_none() { vec![] } else { common() };
            s.says = says;
            let got = go(&mut s, &mut u, &[(k.clone(), Wish::Be(false))], 5);
            assert_eq!((got, &u), (bad.clone().into_iter().map(|t| (k.clone(), t)).collect(), &Undo::default()));
            // Something that can be put back still can after that.
            (s.says, s.there) = (None, common());
            assert_eq!(go(&mut s, &mut u, &[(k.clone(), Wish::Be(false))], 5), []);
            s.says = Some(No::Declined);
            assert_eq!(go(&mut s, &mut u, &[(k.clone(), Wish::Back)], 5), []);
            assert_eq!(u.at(&k, s.get(&k).unwrap()), Back::Yes);
        }
    }
    #[test]
    fn for_everybody_others_have_the_last_word_too() {
        let (k, theirs, mut u) = (common().remove(0), Kept::new(false, 900), Undo::default());
        let mut s = asked(vec![]);
        go(&mut s, &mut u, &[(k.clone(), Wish::Be(false))], 5);
        s.fake.all = vec![(k.clone(), theirs)];
        assert_eq!(go(&mut s, &mut u, &[(k.clone(), Wish::Back)], 5), [(k.clone(), Trouble::Elsewhere)]);
        assert_eq!((s.get(&k), u.at(&k, theirs)), (Ok(theirs), Back::Overtaken));
        // Or while Windows was still asking.
        let (mut s, mut u) = (asked(vec![]), Undo::default());
        let (todo, _) = plan(&s, &mut u, &common(), &[(k.clone(), Wish::Be(false))], 5);
        s.fake.all = vec![(k.clone(), theirs)];
        let said = s.ask(&todo);
        assert_eq!(settle(&s, &mut u, &todo, said), [(k.clone(), Trouble::Elsewhere)]);
        assert_eq!(s.get(&k), Ok(theirs));
    }
    #[test]
    fn the_helper_takes_no_other_order() {
        let (on, off) = ("020000000000000000000000", "030000000807060504030201");
        let m = sum(b"sound driver");
        let good = format!("run:{m}:none:{off}");
        for fine in [good.clone(), format!("run32:{m}:{off}:{on}"), format!("folder:{m}:{off}:060000000000000000000000"), format!("{good},run32:{m}:none:{off}")] {
            assert!(ordered(&fine).is_some(), "{fine}");
        }
        for bad in [
            String::new(),
            ",".into(),
            format!("{good},"),
            format!("{good},{good}"),
            format!("{good}:"),
            format!(" {good}"),
            format!("Run:{m}:none:{off}"),
            format!("user:{m}:none:{off}"),
            format!(r"SOFTWARE\Policies:{m}:none:{off}"),
            format!("run:Sound Driver:none:{off}"),
            format!("run:{}:none:{off}", m.to_uppercase().replace(|c: char| c.is_ascii_digit(), "A")),
            format!("run:{}:none:{off}", &m[1..]),
            // Nothing that is no switching, and nothing Smooth would never write.
            format!("run:{m}:none:none"),
            format!("run:{m}:none:{on}"),
            format!("run:{m}:{off}:{off}"),
            format!("run:{m}:none:070000000000000000000000"),
            format!("run:{m}:060000000000000000000000:030100000000000000000000"),
            format!("run:{m}:none:{}", &off[1..]),
            format!("run:{m}:none:{off}00"),
            format!("run:{m}:none:+3{}", &off[2..]),
            format!("run:{m}:none:é{}", &off[2..]),
        ] {
            assert_eq!(ordered(&bad), None, "{bad}");
        }
        // Any one letter changed gives nothing, or something of the very same kind.
        for i in 0..good.len() {
            for c in ["", "0", "f", "g", ":", ",", "\\", " ", "é"] {
                let s = format!("{}{c}{}", &good[..i], &good[i + 1..]);
                if let Some(o) = ordered(&s) {
                    assert!(o.len() == 1 && o[0].place == Place::AllRun && o[0].from == Kept::Nothing && o[0].to.on() == Some(false) && o[0].to.ours(), "{s}");
                }
            }
        }
        let many = |n: usize| (0..n).map(|i| format!("run:{i:064x}:none:{off}")).collect::<Vec<_>>().join(",");
        assert!(ordered(&many(AT_ONCE)).is_some() && ordered(&many(AT_ONCE + 1)).is_none());
        assert!(many(AT_ONCE).len() < 30_000);
    }
    #[test]
    fn the_helper_changes_only_what_it_finds_itself() {
        let o = |k: &Key| ordered(&order(&[Change { key: k.clone(), from: Kept::Nothing, to: Kept::new(false, 5), old: None }], sum)).unwrap().remove(0);
        let all = common();
        let mut s = Fake::default();
        assert_eq!(carry(&mut s, &[], sum, &o(&all[0])), Err(Trouble::NotMine));
        // One of the same name in another list is another one, and the user's own are not its business.
        let others = [Key::new(Place::AllRun32, "Sound Driver"), Key::new(Place::Run, "Sound Driver")];
        assert_eq!(carry(&mut s, &others, sum, &o(&all[0])), Err(Trouble::NotMine));
        // Two that cannot be told apart are left alone.
        assert_eq!(carry(&mut s, &[all[0].clone(), all[0].clone()], sum, &o(&all[0])), Err(Trouble::NotMine));
        assert_eq!(s.writes.get(), 0);
        assert_eq!(carry(&mut s, &all, sum, &o(&Key::new(Place::AllRun, "SOUND driver"))), Ok(()));
        assert_eq!(s.all, [(all[0].clone(), Kept::new(false, 5))]);
        assert_eq!(carry(&mut s, &all, sum, &o(&all[0])), Err(Trouble::Elsewhere));
        // The user's own have no order at all.
        assert_eq!(order(&[Change { key: key(), from: Kept::Nothing, to: Kept::new(false, 5), old: None }], sum), "");
    }
    #[test]
    fn a_check_asks_nobody() {
        let (k, mut over, mut u) = (common().remove(0), vec![], Undo::default());
        let mut s = Pretend { under: Fake::default(), over: &mut over };
        let (todo, _) = plan(&s, &mut u, &common(), &[(k.clone(), Wish::Be(false))], 5);
        let said = s.ask(&todo);
        assert_eq!(settle(&s, &mut u, &todo, said), []);
        assert_eq!((s.get(&k).unwrap().on(), s.under.writes.get(), u.common()), (Some(false), 0, vec![k]));
    }
    #[test]
    fn the_program_in_a_line() {
        let var = |n: &str| (n.eq_ignore_ascii_case("windir")).then(|| r"C:\Windows".to_string());
        let there = |p: &str| p == r"C:\Program Files\Tide Table\tides.exe";
        for (line, exe) in [
            (r#""C:\Program Files\Tide Table\tides.exe" --hidden"#, Some(r"C:\Program Files\Tide Table\tides.exe")),
            (r"C:\Program Files\Tide Table\tides.exe -x", Some(r"C:\Program Files\Tide Table\tides.exe")),
            (r"%windir%\system32\tray.exe", Some(r"C:\Windows\system32\tray.exe")),
            (r#""%WINDIR%\system32\tray.exe" /a"#, Some(r"C:\Windows\system32\tray.exe")),
            (r"D:\HARBOU~1\mail.exe /min", Some(r"D:\HARBOU~1\mail.exe")),
            ("rundll32.exe some.dll,Start", Some("rundll32.exe")),
            ("", None),
            (r#""""#, None),
            ("   ", None),
        ] {
            assert_eq!(program(line, var, there).as_deref(), exe, "{line}");
        }
    }
    #[test]
    fn what_it_takes() {
        let r = |path: &str, memory| Running { file: file(path).into(), path: path.into(), memory };
        let all = [
            r(r"C:\Tide\tides.exe", Some(30)),
            r(r"c:\tide\TIDES.exe", Some(12)),
            r(r"D:\Other\tides.exe", Some(500)),
            r(r"C:\Program Files\WindowsApps\Harbour.Chat_24.1.0.0_x64__abc123\chat.exe", Some(70)),
            r(r"C:\Program Files\WindowsApps\Harbour.Chat_24.1.0.0_x64__other\chat.exe", Some(7000)),
            r(r"C:\Windows\System32\rundll32.exe", Some(5)),
            Running { file: "guarded.exe".into(), path: String::new(), memory: None },
            r(r"C:\Half\half.exe", None),
            r(r"C:\Program Files\WindowsApps\Shell_1_x64__abc\term.exe", Some(5)),
        ];
        let links = r"C:\Users\a\AppData\Local\Microsoft\WindowsApps";
        for (exe, is) in [
            (r"C:\Tide\tides.exe".to_string(), Now::Takes(42)),
            (r"C:\Tide\gone.exe".into(), Now::Stopped),
            (format!(r"{links}\Harbour.Chat_abc123\chat.exe"), Now::Takes(70)),
            (format!(r"{links}\Harbour.Chat_zzz\chat.exe"), Now::Stopped),
            (format!(r"{links}\term.exe"), Now::Unknown),
            (format!(r"{links}\other.exe"), Now::Unknown),
            (r"C:\Windows\System32\rundll32.exe".into(), Now::Unknown),
            (r"C:\Somewhere\Guarded.exe".into(), Now::Unknown),
            (r"C:\Half\half.exe".into(), Now::Unknown),
            (r"C:\Tide\start.cmd".into(), Now::Unknown),
            (r"\\server\share\tides.exe".into(), Now::Unknown),
            (String::new(), Now::Unknown),
        ] {
            assert_eq!(now(&exe, &all), is, "{exe}");
        }
    }
    #[test]
    fn names_and_their_order() {
        let e = |place, name: &str, called: &str| Entry { key: Some(Key::new(place, name)), name: called.into(), ..Default::default() };
        let mut all = vec![
            e(Place::AllRun, "snd", "Sound Driver"),
            e(Place::Run, "TideA", "Tide Table"),
            e(Place::Folder, "Evening tides.lnk", "Tide Table"),
            e(Place::Run, "x", "Élan"),
            e(Place::Run, "y", "Zebra"),
            e(Place::Run, "z", "مرفأ البريد"),
            e(Place::AllRun, "tide table", "tide table"),
        ];
        arrange(&mut all);
        let names: Vec<_> = all.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Élan", "Tide Table (Evening tides)", "Tide Table (TideA)", "Zebra", "مرفأ البريد", "Sound Driver", "tide table"]);
        assert_eq!((plain(&Key::new(Place::Run, "a.b")), plain(&Key::new(Place::Folder, ".lnk"))), ("a.b", ".lnk"));
        assert!(!counts("Desktop.ini") && counts("desktop.ini.lnk"));
    }
}
