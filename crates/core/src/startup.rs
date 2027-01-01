//! What starts with Windows, and the switches Task Manager has for it.
//!
//! An entry is never changed or taken away. Whether it starts is written next to it, in 12 bytes that Microsoft does not document: the
//! first one is even for on and odd for off, and the last eight are the time it was switched off. Without them it starts.
use crate::debloat::No;
use crate::i18n::tr;
use crate::orders::{Job, To};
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
    /// The key its switches are in, below [`APPROVED`].
    pub fn switches(self) -> &'static str {
        match self {
            Place::Run | Place::AllRun => "Run",
            Place::AllRun32 => "Run32",
            Place::Folder | Place::AllFolder => "StartupFolder",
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
    /// Windows does not tell capital letters from small ones here. It goes sign by sign, so that `ß` is not `SS`.
    pub fn is(&self, o: &Key) -> bool {
        self.place == o.place && self.name.chars().map(capital).eq(o.name.chars().map(capital))
    }
}
/// The capital letter of a sign, where Windows has the same pair. Its table is older than the one here, so this keeps to the letters of Europe:
/// two names that are one for Windows are only found by their exact name then, but never is one taken for the other.
fn capital(c: char) -> char {
    let known = |c: char| matches!(c, '\0'..='\u{24f}' | '\u{386}'..='\u{523}' | '\u{531}'..='\u{587}' | '\u{1e00}'..='\u{1eff}' | '\u{ff21}'..='\u{ff5a}');
    let mut up = c.to_uppercase();
    match (up.next(), up.next()) {
        // `ς` and `ſ` have a capital letter that is the one of another.
        (Some(u), None) if known(c) && known(u) && u.to_lowercase().eq([c]) => u,
        _ => c,
    }
}
/// The one that is meant: with that very name, or else with one that is the same to Windows.
fn find<'a, T>(all: &'a [T], key: impl Fn(&T) -> &Key, k: &Key) -> Option<&'a T> {
    all.iter().find(|t| key(t) == k).or_else(|| all.iter().find(|t| key(t).is(k)))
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
        Err(Trouble::Undone)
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
    /// What is said about each of them, in the same order. Whether it was done is in the values.
    fn ask(&mut self, all: &[Change]) -> Vec<Result<(), No>>;
    /// What others have written while the last question was open. The program of Windows does not look, and has written over it.
    fn meanwhile(&self) -> Vec<(Key, Kept)> {
        vec![]
    }
}
/// What others have written in between is what there was before, and has to come back. If it was the same thing, it is theirs.
pub fn overtaken(undo: &mut Undo, todo: &[Change], meanwhile: &[(Key, Kept)]) {
    for (k, v) in meanwhile {
        let ours = |w: &Was| w.key == *k && todo.iter().any(|c| c.key == *k && c.to == w.left);
        undo.0.retain(|w| !ours(w) || v.on() != w.left.on());
        undo.0.iter_mut().filter(|w| ours(w) && v.on().is_some()).for_each(|w| w.was = *v);
    }
}
impl<S: Store> Ask for Pretend<'_, S> {
    fn ask(&mut self, all: &[Change]) -> Vec<Result<(), No>> {
        for c in all.iter().filter(|c| self.get(&c.key) == Ok(c.from)).collect::<Vec<_>>() {
            let _ = self.put(&c.key, c.to);
        }
        vec![Ok(()); all.len()]
    }
}

/// Where Windows keeps the switches.
pub const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

/// The same for the programs of Windows that do what needs an administrator.
pub fn job(c: &Change) -> Option<Job> {
    let to = match c.to {
        Kept::Bytes(b) => To::Bytes(b),
        Kept::Nothing => To::Nothing,
        Kept::Odd => return None,
    };
    let k = &c.key;
    (!k.place.mine() && c.from.on() != c.to.on()).then(|| Job { key: format!(r"HKLM\{APPROVED}\{}", k.place.switches()), name: k.name.clone(), to, clear: false })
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
    let key = find(there, |t| t, k).filter(|t| !t.place.mine()).ok_or(Trouble::NotMine)?.clone();
    if !crate::orders::takes(&key.name) {
        return Err(Trouble::Name);
    }
    let from = s.get(&key).map_err(Trouble::Refused)?;
    let old = undo.of(&key).cloned();
    let home = old.as_ref().filter(|o| o.left == from && !o.over).map(|o| o.was);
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
            undo.0.push(Was { key: key.clone(), was: from, left, over: false, asked: now });
            left
        }
    };
    Ok(Some(Change { key, from, to, old }))
}
/// What has become of it. Only what is there now counts, and not what anybody says about it.
pub fn settle(s: &impl Store, undo: &mut Undo, todo: &[Change], said: &[Result<(), No>]) -> Vec<(Key, Trouble)> {
    let mut bad = vec![];
    for (c, said) in todo.iter().zip(said) {
        let is = s.get(&c.key);
        if let (Err(No::Late(e)), true) = (said, is != Ok(c.to)) {
            // It may still be done, and then there has to be a way back.
            bad.push((c.key.clone(), Trouble::Refused(e.clone())));
            continue;
        }
        undo.0.iter_mut().filter(|w| w.key == c.key).for_each(|w| w.asked = 0);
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
        bad.extend(match said {
            // Saying no is an answer and no mistake.
            Err(No::Declined) => None,
            Err(No::Failed(e)) if is == Ok(c.from) || !e.is_empty() => Some((c.key.clone(), Trouble::Refused(e.clone()))),
            Ok(()) if is == Ok(c.from) => Some((c.key.clone(), Trouble::Undone)),
            _ => Some((c.key.clone(), is.err().map_or(Trouble::Elsewhere, Trouble::Refused))),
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
    /// The programs of Windows that are asked do not take its name for what it is.
    Name,
    /// What it was could not be written down, so nothing was changed.
    Unsaved(String),
    /// Windows did not do it, and what it says about that.
    Refused(String),
    /// It was done, and something has put it back at once.
    Undone,
    /// Somebody else has switched it in the meantime.
    Elsewhere,
}

/// What an entry was before it was switched here, and what was written then.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Was {
    key: Key,
    was: Kept,
    left: Kept,
    /// Somebody else has switched it since. That it is the same again later says nothing any more.
    #[serde(default)]
    over: bool,
    /// When this was written, as a file time, as long as it is open what comes of it.
    #[serde(default)]
    asked: u64,
}
/// Ten minutes. A question of Windows is answered by then, or it was closed.
const OPEN: u64 = 600 * 10_000_000;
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
            // On or off is all there is to put back, and from what Smooth has written.
            let way = w.left.ours() && w.was.on().is_some_and(|b| w.left.on() == Some(!b));
            if fine && way && out.len() < MOST && !out.iter().any(|o| o.key.is(&w.key)) {
                out.push(w);
            }
        }
        Undo(out)
    }
    fn of(&self, k: &Key) -> Option<&Was> {
        find(&self.0, |w| &w.key, k)
    }
    fn drop(&mut self, k: &Key) {
        if let Some(k) = self.of(k).map(|w| w.key.clone()) {
            self.0.retain(|w| w.key != k);
        }
    }
    /// What was put back by somebody else is no longer ours, also if it is switched once more. Not while it is open what comes of a question.
    /// Says whether anything is different now.
    pub fn tidy(&mut self, s: &impl Store, now: u64) -> bool {
        let before = self.clone();
        self.0.retain_mut(|w| {
            let Ok(is) = s.get(&w.key) else { return true };
            if now.abs_diff(w.asked) < OPEN {
                return true;
            }
            w.over |= is != w.left;
            is != w.was
        });
        *self != before
    }
    /// What there is to put back at an entry that is like this by now.
    pub fn at(&self, k: &Key, now: Kept) -> Back {
        match self.of(k) {
            None => Back::No,
            Some(w) if w.was == now => Back::No,
            Some(w) if w.left == now && !w.over => Back::Yes,
            Some(_) => Back::Overtaken,
        }
    }
    /// Those for everybody that something can be put back at, as far as is known here. Of `there`: what was removed since has no switch.
    pub fn common(&self, there: &[Key]) -> Vec<Key> {
        self.keys().into_iter().filter(|k| !k.place.mine() && there.iter().any(|t| t.is(k))).collect()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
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
    let before = undo.of(k).filter(|w| w.left == is && !w.over).map(|w| w.was);
    if before.is_some_and(|b| b.on() == Some(on)) {
        // Switching it back is the same as taking it back.
        return back(s, undo, keep, there, k);
    }
    let left = Kept::new(on, now);
    let old = undo.clone();
    undo.drop(k);
    undo.0.push(Was { key: k.clone(), was: before.unwrap_or(is), left, over: false, asked: 0 });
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
        if is != w.left || w.over {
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
    find(there, |t| t, k).filter(|t| t.place.mine()).ok_or(Trouble::NotMine)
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
impl Now {
    /// Of all these. One that does not say what it takes runs all the same.
    pub fn sum<'a>(all: impl Iterator<Item = &'a Running>) -> Now {
        all.fold(Now::Stopped, |sum, r| match (sum, r.memory) {
            (Now::Stopped, Some(m)) => Now::Takes(m),
            (Now::Takes(n), Some(m)) => Now::Takes(n + m),
            _ => Now::Unknown,
        })
    }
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
    /// Another entry starts the same program, and what it takes is counted for both.
    pub shared: bool,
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
    // The lists for programs of 32 and of 64 bit, or a list and a folder, can have the same name as well.
    let twin: Vec<bool> = all.iter().map(|e| all.iter().filter(|o| o.mine() == e.mine() && o.name.to_lowercase() == e.name.to_lowercase()).count() > 1).collect();
    for (e, _) in all.iter_mut().zip(twin).filter(|t| t.1) {
        match &e.key {
            Some(k) if k.place == Place::AllRun32 => e.name = format!("{} ({})", e.name, tr("32-bit")),
            Some(k) if plain(k) != k.name => e.name = format!("{} ({})", e.name, k.name),
            _ => {}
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

/// What an entry starts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Program {
    pub path: String,
    pub args: String,
    /// The file itself, where a folder on the way only points to another one.
    pub real: String,
    /// Whether the line really says where the path ends. If not, `path` is all of it.
    pub sure: bool,
}
impl Program {
    pub fn new(path: &str, args: &str) -> Program {
        Program { path: path.into(), args: args.into(), real: path.into(), sure: true }
    }
    /// An updater that is only a step on the way to the program it is told: `Update.exe --processStart Chat.exe`. Empty if that is not plain to see.
    fn leads_to(&self) -> Option<String> {
        file(&self.real).eq_ignore_ascii_case("update.exe").then_some(())?;
        let args = self.args.replace('=', " ");
        // The name of a file has no quotes in it, so they can only be around one.
        let words: Vec<&str> = args.split('"').enumerate().flat_map(|(i, t)| if i % 2 == 1 { vec![t] } else { t.split_whitespace().collect() }).collect();
        let at = words.iter().position(|w| ["--processstart", "--processstartandwait"].contains(&w.to_lowercase().as_str()))?;
        let name = words.get(at + 1).copied().filter(|n| !n.contains(['\\', '/', ':']) && !n.starts_with('-')).unwrap_or_default();
        Some(if name.is_empty() || name.to_lowercase().ends_with(".exe") { name.into() } else { format!("{name}.exe") })
    }
    /// What two entries have in common that start the same.
    pub fn target(&self) -> String {
        format!("{}|{}", self.real, self.leads_to().unwrap_or_default()).to_lowercase()
    }
}
/// The program in a command line; `None` if it starts nothing.
pub fn program(line: &str, var: impl Fn(&str) -> Option<String>, there: impl Fn(&str) -> bool) -> Option<Program> {
    let line = buttons::expand(line, var);
    let line = line.trim();
    let (exe, args) = removal::split(line, &there);
    // Windows takes both.
    let straight = |p: &str| p.trim().replace('/', "\\");
    let more = format!("{exe}.exe");
    let mut p = Program::new(&straight(if !there(&exe) && there(&more) { &more } else { &exe }), &args);
    if !line.starts_with('"') && exe.contains(['\\', '/']) && !there(&exe) {
        // Without quotes only the files there are say where it ends. Windows tries them in this order too, and with `.exe` behind them.
        let stops = line.char_indices().filter(|c| c.1 == ' ').map(|c| c.0).chain([line.len()]);
        let found = stops.flat_map(|i| [(line[..i].to_string(), i), (format!("{}.exe", &line[..i]), i)]).find(|f| there(&f.0));
        let named = [".exe", ".cmd", ".bat", ".com"].iter().any(|e| exe.to_lowercase().ends_with(e));
        match found {
            Some((f, i)) => p = Program::new(&straight(&f), line[i..].trim()),
            None if !named && line.contains(' ') => p = Program { sure: false, ..Program::new(line, "") },
            None => {}
        }
    }
    Some(p).filter(|p| !p.path.is_empty())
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
    const ALL: [&str; 32] = [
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
        "py",
        "pyw",
        "node",
        "deno",
        "bun",
        "dotnet",
        "ruby",
        "rubyw",
        "perl",
        "wperl",
        "php",
        "php-win",
        "bash",
        "sh",
        "wt",
        "wsl",
        "wslg",
        "dllhost",
    ];
    // These have their version or their kind in the name.
    const SORTS: [&str; 3] = ["python", "autohotkey", "autoit3"];
    let name = file(path).to_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    ALL.contains(&name) || SORTS.iter().any(|s| name.starts_with(s))
}
/// Which of them start the same as another one, so that what it takes is that of both.
pub fn together(all: &[Program]) -> Vec<bool> {
    let targets: Vec<String> = all.iter().map(Program::target).collect();
    targets.iter().map(|t| targets.iter().filter(|o| *o == t).count() > 1).collect()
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
pub fn now(p: &Program, all: &[Running]) -> Now {
    let exe = p.real.as_str();
    // A script or a document is opened by some other program, and a name without a folder could be anywhere.
    if !p.sure || !exe.to_lowercase().ends_with(".exe") || !exe.contains('\\') || far(exe) || hosts(exe) {
        return Now::Unknown;
    }
    let called = |r: &Running, name: &str| r.file.eq_ignore_ascii_case(name);
    if let Some(app) = p.leads_to() {
        // It is in a folder with its version, which changes with every update.
        let folder = exe[..exe.len() - file(exe).len()].to_lowercase();
        let inside = |r: &&Running| called(r, &app) && r.path.to_lowercase().starts_with(&folder);
        let hidden = all.iter().any(|r| r.path.is_empty() && called(r, &app));
        return if app.is_empty() || hidden { Now::Unknown } else { Now::sum(all.iter().filter(inside)) };
    }
    // A link of a Store app that does not name its package could lead anywhere.
    let blind = exe.to_lowercase().contains(r"\microsoft\windowsapps\") && package(exe).is_none();
    if all.iter().any(|r| (r.path.is_empty() || blind) && called(r, file(exe))) {
        return Now::Unknown;
    }
    match Now::sum(all.iter().filter(|r| runs(exe, r))) {
        Now::Stopped if blind => Now::Unknown,
        // The folder may have pointed to an older version when that was started.
        Now::Stopped if p.path.to_lowercase() != exe.to_lowercase() && all.iter().any(|r| called(r, file(exe))) => Now::Unknown,
        n => n,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orders::{self, play};
    use std::cell::Cell;

    const SYSTEM: &str = r"C:\Windows\system32";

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
            assert_eq!(e, Err(if refuses { Trouble::Refused("denied".into()) } else { Trouble::Undone }));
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
        let was = |place, name: &str, was| Was { key: Key::new(place, name), was, left: Kept::new(true, 0), over: false, asked: 0 };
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
        let mut s = with(&key(), Kept::new(true, 0));
        assert_eq!(all_back(&mut s, &mut u, &mut fine, &[key()]), []);
        assert_eq!(s.all, [(key(), bytes(3, 0))]);
        // Bytes of another length are no value at all.
        assert!(serde_json::from_str::<Undo>(&text.replace("[3,0,0,0,", "[3,0,0,")).is_err());
        let many = Undo((0..5000).map(|i| was(Place::Run, &i.to_string(), bytes(3, 0))).collect());
        assert_eq!(many.checked().0.len(), MOST);
        // From off to off is no way back, and it must not stand in the way of the others.
        for (w, left) in [(bytes(3, 0), Kept::new(false, 9)), (Kept::Nothing, Kept::new(true, 0)), (bytes(3, 0), bytes(6, 1)), (Kept::Nothing, bytes(7, 0)), (bytes(2, 0), Kept::Nothing)] {
            assert_eq!(Undo(vec![Was { left, ..was(Place::AllRun, "Sound Driver", w) }]).checked(), Undo::default(), "{w:?} {left:?}");
        }
        // One from an older version, which did not write down as much.
        let old = r#"[{"key":{"place":"AllRun","name":"Sound Driver"},"was":"Nothing","left":{"Bytes":[3,0,0,0,1,0,0,0,0,0,0,0]}}]"#;
        assert_eq!(serde_json::from_str::<Undo>(old).unwrap().checked().0.len(), 1);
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
    /// The registry with `reg.exe` behind the question of Windows.
    struct Asked {
        fake: Fake,
        says: Option<No>,
        asked: usize,
    }
    impl Store for Asked {
        fn get(&self, k: &Key) -> Result<Kept, String> {
            self.fake.get(k)
        }
        fn set(&mut self, _: &Key, _: &[u8; 12]) -> Result<(), String> {
            panic!("only reg.exe does that")
        }
        fn remove(&mut self, _: &Key) -> Result<(), String> {
            panic!("only reg.exe does that")
        }
    }
    impl Ask for Asked {
        fn ask(&mut self, all: &[Change]) -> Vec<Result<(), No>> {
            let jobs: Vec<_> = all.iter().map(job).collect();
            let still: Vec<bool> = all.iter().map(|c| self.fake.get(&c.key) == Ok(c.from)).collect();
            orders::ask(
                &jobs,
                SYSTEM,
                |i| still[i],
                |call, _| {
                    self.asked += 1;
                    if let Some(n) = &self.says {
                        return Err(n.clone());
                    }
                    match play::run(call, SYSTEM, |w| reg(&mut self.fake, w)) {
                        0 if call.single => Ok(()),
                        _ => Err(No::Failed(String::new())),
                    }
                },
            )
        }
    }
    /// `reg.exe`, with this registry.
    fn reg(f: &mut Fake, w: &[&str]) -> i32 {
        let sub = w[1].strip_prefix(r"HKLM\").unwrap().strip_prefix(APPROVED).unwrap();
        let place = [Place::AllRun, Place::AllRun32, Place::AllFolder].into_iter().find(|p| sub[1..] == *p.switches()).unwrap();
        let k = Key::new(place, w[3]);
        let r = match w {
            ["add", _, "/v", _, "/t", "REG_BINARY", "/d", d, "/f"] => {
                let b: Vec<u8> = (0..12).map(|i| u8::from_str_radix(&d[2 * i..2 * i + 2], 16).unwrap()).collect();
                f.set(&k, &b.try_into().unwrap())
            }
            ["delete", _, "/v", _, "/f"] => f.remove(&k),
            w => panic!("{w:?}"),
        };
        r.is_err() as i32
    }
    fn common() -> Vec<Key> {
        vec![Key::new(Place::AllRun, "Sound Driver"), Key::new(Place::AllRun32, "Sound Driver"), Key::new(Place::AllFolder, "مرفأ.lnk")]
    }
    fn asked_with(all: Vec<(Key, Kept)>) -> Asked {
        Asked { fake: Fake { all, ..Default::default() }, says: None, asked: 0 }
    }
    fn go(s: &mut Asked, u: &mut Undo, want: &[(Key, Wish)], now: u64) -> Vec<(Key, Trouble)> {
        let (todo, mut bad) = plan(s, u, &[common(), vec![key()]].concat(), want, now);
        if !todo.is_empty() {
            let said = s.ask(&todo);
            bad.extend(settle(s, u, &todo, &said));
        }
        // It is the same after a visit to the file.
        *u = serde_json::from_str::<Undo>(&serde_json::to_string(u).unwrap()).unwrap().checked();
        bad
    }
    #[test]
    fn for_everybody_it_goes_through_windows_and_back() {
        for was in [Kept::Nothing, bytes(2, 0), bytes(6, 9), bytes(3, 4), bytes(7, 1)] {
            for k in common() {
                for by in [Wish::Back, Wish::Be(was.on().unwrap())] {
                    let mut s = asked_with(if was == Kept::Nothing { vec![] } else { vec![(k.clone(), was)] });
                    let mut u = Undo::default();
                    assert_eq!(go(&mut s, &mut u, &[(k.clone(), Wish::Be(was.on() == Some(false)))], 5), []);
                    let is = s.get(&k).unwrap();
                    assert_eq!((is.on() != was.on(), u.at(&k, is), u.common(&common())), (true, Back::Yes, vec![k.clone()]));
                    assert!(common().iter().filter(|o| !o.is(&k)).all(|o| s.get(o) == Ok(Kept::Nothing)));
                    assert_eq!(go(&mut s, &mut u, &[(k.clone(), by)], 6), []);
                    assert_eq!((s.get(&k), u, s.asked), (Ok(was), Undo::default(), 2), "{was:?}");
                }
            }
        }
    }
    #[test]
    fn several_need_one_question_and_none_needs_none() {
        let (mut s, mut u) = (asked_with(vec![]), Undo::default());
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
        let refused = |e: &str| Some(Trouble::Refused(e.into()));
        // The last one: `reg.exe` ends with an error.
        for (says, bad) in [(Some(No::Declined), None), (Some(No::Failed("gone".into())), refused("gone")), (None, refused(""))] {
            let (mut s, mut u) = (asked_with(vec![]), Undo::default());
            s.fake.refuses = says.is_none();
            s.says = says;
            let got = go(&mut s, &mut u, &[(k.clone(), Wish::Be(false))], 5);
            assert_eq!((got, &u), (bad.clone().into_iter().map(|t| (k.clone(), t)).collect(), &Undo::default()));
            // Something that can be put back still can after that.
            (s.says, s.fake.refuses) = (None, false);
            assert_eq!(go(&mut s, &mut u, &[(k.clone(), Wish::Be(false))], 5), []);
            s.says = Some(No::Declined);
            assert_eq!(go(&mut s, &mut u, &[(k.clone(), Wish::Back)], 5), []);
            assert_eq!(u.at(&k, s.get(&k).unwrap()), Back::Yes);
        }
    }
    #[test]
    fn for_everybody_others_have_the_last_word_too() {
        let (k, theirs, mut u) = (common().remove(0), Kept::new(false, 900), Undo::default());
        let mut s = asked_with(vec![]);
        go(&mut s, &mut u, &[(k.clone(), Wish::Be(false))], 5);
        s.fake.all = vec![(k.clone(), theirs)];
        assert_eq!(go(&mut s, &mut u, &[(k.clone(), Wish::Back)], 5), [(k.clone(), Trouble::Elsewhere)]);
        assert_eq!((s.get(&k), u.at(&k, theirs)), (Ok(theirs), Back::Overtaken));
        // Or before Windows has asked.
        let (mut s, mut u) = (asked_with(vec![]), Undo::default());
        let (todo, _) = plan(&s, &mut u, &common(), &[(k.clone(), Wish::Be(false))], 5);
        s.fake.all = vec![(k.clone(), theirs)];
        let said = s.ask(&todo);
        assert_eq!(settle(&s, &mut u, &todo, &said), [(k.clone(), Trouble::Elsewhere)]);
        assert_eq!((s.get(&k), s.asked), (Ok(theirs), 0));
        // Something watches over it, and puts it back at once.
        let (mut s, mut u) = (asked_with(vec![]), Undo::default());
        s.fake.guarded = true;
        assert_eq!(go(&mut s, &mut u, &[(k.clone(), Wish::Be(false))], 5), [(k, Trouble::Undone)]);
    }
    #[test]
    fn what_windows_is_told_is_one_of_three_keys() {
        for (k, sub) in common().into_iter().zip(["Run", "Run32", "StartupFolder"]) {
            for (from, to) in [(Kept::Nothing, Kept::new(false, 5)), (Kept::new(false, 5), Kept::Nothing), (bytes(3, 4), Kept::new(true, 0))] {
                let c = Change { key: k.clone(), from, to, old: None };
                let call = orders::calls(&[job(&c).unwrap()], SYSTEM).remove(0);
                assert!(call.single);
                play::run(&call, SYSTEM, |w| {
                    let key = format!(r"HKLM\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\{sub}");
                    assert_eq!((w[1], w[2], w[3]), (key.as_str(), "/v", k.name.as_str()));
                    match to {
                        Kept::Bytes(b) => assert_eq!((w[0], &w[4..]), ("add", &["/t", "REG_BINARY", "/d", &b.map(|b| format!("{b:02x}")).concat(), "/f"][..])),
                        _ => assert_eq!((w[0], &w[4..]), ("delete", &["/f"][..])),
                    }
                    0
                });
                // Not for the user's own, which need nobody, and only to switch.
                assert_eq!(job(&Change { key: key(), ..c.clone() }), None);
                assert_eq!(job(&Change { to: from, ..c.clone() }), None);
                assert_eq!(job(&Change { to: Kept::Odd, ..c }), None);
            }
        }
    }
    #[test]
    fn strange_names_are_switched_or_refused() {
        for (name, asked) in [("100% Mute", 2), ("-x", 2), ("a & b | <c> (d) 'e'", 1), (r"ends\", 1), ("😀", 1), ("/f", 2), (" x", 1)] {
            let (odd, plain) = (Key::new(Place::AllRun, name), common().remove(0));
            let there = [odd.clone(), plain.clone()];
            let (mut s, mut u) = (asked_with(vec![]), Undo::default());
            let want = there.clone().map(|k| (k, Wish::Be(false)));
            let (todo, mut bad) = plan(&s, &mut u, &there, &want, 5);
            let said = s.ask(&todo);
            bad.extend(settle(&s, &mut u, &todo, &said));
            let refused = name.starts_with(' ');
            assert_eq!(bad, if refused { vec![(odd.clone(), Trouble::Name)] } else { vec![] }, "{name}");
            assert_eq!((s.get(&odd).unwrap().on(), s.get(&plain).unwrap().on(), s.asked), (Some(refused), Some(false), asked), "{name}");
            assert_eq!(u.common(&there).len(), if refused { 1 } else { 2 });
        }
    }
    /// `reg.exe` writes over what somebody else has changed since the question came up. Then that is what comes back.
    #[test]
    fn what_was_changed_meanwhile_comes_back() {
        let k = common().remove(0);
        let other = |n: u8| Kept::Bytes([n, 0, 0, 0, 7, 7, 7, 7, 7, 7, 7, 7]);
        for (wish, theirs, back) in [(false, other(6), Some(other(6))), (false, other(3), None), (false, Kept::Odd, Some(other(2))), (true, other(3), None)] {
            let was = other(if wish { 3 } else { 2 });
            let (mut s, mut u) = (asked_with(vec![(k.clone(), was)]), Undo::default());
            let (todo, _) = plan(&s, &mut u, &common(), &[(k.clone(), Wish::Be(wish))], 5);
            let said = s.ask(&todo);
            overtaken(&mut u, &todo, &[(k.clone(), theirs)]);
            assert_eq!(settle(&s, &mut u, &todo, &said), []);
            assert_eq!(s.get(&k).unwrap().on(), Some(wish));
            if wish {
                // What came back is not what was there, and can come back too.
                assert_eq!(u.at(&k, s.get(&k).unwrap()), Back::Yes);
                continue;
            }
            let (todo, _) = plan(&s, &mut u, &common(), &[(k.clone(), Wish::Back)], 5);
            assert_eq!(todo.first().map(|c| c.to), back, "{theirs:?}");
        }
    }
    #[test]
    fn a_check_asks_nobody() {
        let (k, mut over, mut u) = (common().remove(0), vec![], Undo::default());
        let mut s = Pretend { under: Fake::default(), over: &mut over };
        let (todo, _) = plan(&s, &mut u, &common(), &[(k.clone(), Wish::Be(false))], 5);
        let said = s.ask(&todo);
        assert_eq!(settle(&s, &mut u, &todo, &said), []);
        assert_eq!((s.get(&k).unwrap().on(), s.under.writes.get(), u.common(&common())), (Some(false), 0, vec![k]));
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
            assert_eq!(program(line, var, there).map(|p| p.path).as_deref(), exe, "{line}");
        }
    }
    #[test]
    fn a_line_without_quotes_is_read_as_windows_does() {
        let files = [r"C:\Program Files\Tools\start.vbs", r"C:\Program Files\Tide Table\tides.exe", r"C:/Program Files/Qt App/qt.exe", r"C:\Short\go.ahk"];
        let p = |line: &str| program(line, |_| None, |p| files.contains(&p)).unwrap();
        for (line, path, args) in [
            (r"C:\Program Files\Tools\start.vbs", r"C:\Program Files\Tools\start.vbs", ""),
            (r"C:\Program Files\Tools\start.vbs /x y", r"C:\Program Files\Tools\start.vbs", "/x y"),
            (r"C:\Program Files\Tools\start.vbs C:\a.exe", r"C:\Program Files\Tools\start.vbs", r"C:\a.exe"),
            (r"C:\Program Files\Tide Table\tides /min", r"C:\Program Files\Tide Table\tides.exe", "/min"),
            (r#""C:\Program Files\Tide Table\tides" /min"#, r"C:\Program Files\Tide Table\tides.exe", "/min"),
            ("C:/Program Files/Qt App/qt.exe --tray", r"C:\Program Files\Qt App\qt.exe", "--tray"),
            (r"C:\Short\go.ahk a b", r"C:\Short\go.ahk", "a b"),
            // Gone, but it is plain what it was.
            (r"C:\Program Files\Other App\other.exe /x", r"C:\Program Files\Other App\other.exe", "/x"),
            (r"C:\Short\other.ahk", r"C:\Short\other.ahk", ""),
            ("cmd /c start x", "cmd", "/c start x"),
        ] {
            assert_eq!(p(line), Program::new(path, args), "{line}");
        }
        // Nobody knows where that one ends, so nobody can say that it is gone.
        for line in [r"C:\Program Files\Tools\other.vbs", r"C:\My v1.2 Tools\other.ahk /x", r"\\server\a share\x.vbs"] {
            let p = p(line);
            assert_eq!((p.path.as_str(), p.sure, now(&p, &[])), (line, false, Now::Unknown));
        }
    }
    #[test]
    fn what_runs_is_not_said_to_be_stopped() {
        let r = |path: &str, mb: u64| Running { file: file(path).into(), path: path.into(), memory: Some(mb) };
        let all = [
            r(r"C:\Users\a\AppData\Local\Chat\app-1.0.9\Chat.exe", 400),
            r(r"C:\Users\a\AppData\Local\Chat\app-1.0.9\Chat.exe", 50),
            r(r"C:\Users\a\AppData\Local\Chatter\Chat.exe", 7),
            r(r"C:\Program Files\Qt App\qt.exe", 90),
            r(r"C:\scoop\apps\reef\1.2.3\reef.exe", 20),
            Running { file: "shy.exe".into(), path: String::new(), memory: None },
        ];
        let update = r"C:\Users\a\AppData\Local\Chat\Update.exe";
        for (args, is) in [
            ("--processStart Chat.exe", Now::Takes(450)),
            (r#"--processStart "Chat.exe" --process-start-args "--hidden""#, Now::Takes(450)),
            ("--hidden --ProcessStart=chat", Now::Takes(450)),
            ("--processStartAndWait Chat.exe", Now::Takes(450)),
            ("--processStart Other.exe", Now::Stopped),
            ("--processStart shy.exe", Now::Unknown),
            (r"--processStart ..\Chat.exe", Now::Unknown),
            ("--processStart", Now::Unknown),
            // An updater that starts nothing else is a program like any other.
            ("--check", Now::Stopped),
        ] {
            assert_eq!(now(&Program::new(update, args), &all), is, "{args}");
        }
        assert_eq!(now(&program("C:/Program Files/Qt App/qt.exe --tray", |_| None, |_| true).map(|_| Program::new(r"C:\Program Files\Qt App\qt.exe", "")).unwrap(), &all), Now::Takes(90));
        // Nobody knows where a name alone leads.
        assert_eq!(now(&Program::new("boat.exe", ""), &all), Now::Unknown);
        // Through a folder that only points to another one, which may have pointed elsewhere before.
        let reef = |real: &str| Program { real: real.into(), ..Program::new(r"C:\scoop\apps\reef\current\reef.exe", "") };
        assert_eq!(now(&reef(r"C:\scoop\apps\reef\1.2.3\reef.exe"), &all), Now::Takes(20));
        assert_eq!(now(&reef(r"C:\scoop\apps\reef\1.2.4\reef.exe"), &all), Now::Unknown);
        assert_eq!(now(&reef(r"C:\scoop\apps\reef\1.2.4\reef.exe"), &all[..3]), Now::Stopped);
    }
    #[test]
    fn what_several_entries_start_is_counted_together() {
        let p = Program::new;
        let all = [p(r"C:\Tide\tides.exe", "-a"), p(r"c:\tide\Tides.exe", "-b"), p(r"C:\Chat\Update.exe", "--processStart A.exe"), p(r"C:\Chat\Update.exe", "--processStart B.exe"), p("x", "")];
        assert_eq!(together(&all), [true, true, false, false, false]);
        for h in ["AutoHotkey.exe", "AutoHotkeyU64.exe", "AutoHotkey64.exe", "py.exe", "pyw.exe", "python3.12.exe", "PYTHONW.EXE", "AutoIt3_x64.exe", "ruby.exe"] {
            assert!(hosts(&format!(r"C:\Tools\{h}")), "{h}");
        }
        assert!(!hosts(r"C:\Tools\pyre.exe") && !hosts(r"C:\Tools\shell.exe"));
    }
    #[test]
    fn names_windows_tells_apart() {
        for (a, b) in [("STRA\u{1e9e}E", "straße"), ("\u{212a}eys", "keys"), ("\u{212b}ngstrom", "ångstrom"), ("ıI", "II"), ("STRASSE", "straße")] {
            let all = [Key::new(Place::Run, a), Key::new(Place::Run, b)];
            assert!(!all[0].is(&all[1]), "{a} {b}");
            let (mut f, mut u) = (Fake::default(), Undo::default());
            switch(&mut f, &mut u, &mut fine, &all, &all[1], false, 5).unwrap();
            assert_eq!((&f.all[0].0, u.at(&all[0], Kept::Nothing)), (&all[1], Back::No));
        }
        // The very name counts more than one that only looks the same.
        let all = [Key::new(Place::AllRun, "TIDES"), Key::new(Place::AllRun, "tides")];
        let (todo, _) = plan(&Fake::default(), &mut Undo::default(), &all, &[(all[1].clone(), Wish::Be(false))], 5);
        assert_eq!(todo[0].key, all[1]);
        assert!(Key::new(Place::Run, "ÉLAN Привет").is(&Key::new(Place::Run, "élan ПРИВЕТ")));
    }
    #[test]
    fn what_was_put_back_elsewhere_is_not_ours_any_more() {
        const DAY: u64 = 864_000_000_000;
        let (k, on, off) = (key(), Kept::new(true, 0), |t| Kept::new(false, t));
        let there = [k.clone()];
        // Task Manager puts back exactly what was there, and then does the same as Smooth did, which looks the same.
        for (was, mid) in [(off(1), off(1)), (off(1), off(2 * DAY)), (off(1), Kept::Odd)] {
            let (mut s, mut u) = (with(&k, was), Undo::default());
            switch(&mut s, &mut u, &mut fine, &there, &k, true, DAY).unwrap();
            assert!(!u.tidy(&s, DAY) && u.at(&k, on) == Back::Yes);
            s.all = vec![(k.clone(), mid)];
            assert!(u.tidy(&s, 3 * DAY) && !u.tidy(&s, 3 * DAY));
            s.all = vec![(k.clone(), on)];
            u.tidy(&s, 3 * DAY);
            assert_ne!(u.at(&k, on), Back::Yes, "{mid:?}");
            all_back(&mut s, &mut u, &mut fine, &there);
            assert_eq!(s.get(&k), Ok(on));
            // Switched here once more, it goes back to that.
            switch(&mut s, &mut u, &mut fine, &there, &k, false, 4 * DAY).unwrap();
            back(&mut s, &mut u, &mut fine, &there, &k).unwrap();
            assert_eq!(s.get(&k), Ok(on));
        }
        // Smooth ended after writing down and before changing anything.
        let mut u = Undo(vec![Was { key: k.clone(), was: off(1), left: on, over: false, asked: 0 }]);
        assert!(u.tidy(&with(&k, off(1)), DAY) && u.is_empty());
    }
    #[test]
    fn a_late_answer_can_still_be_undone() {
        const DAY: u64 = 864_000_000_000;
        let k = common().remove(0);
        let (mut s, mut u) = (asked_with(vec![]), Undo::default());
        let (todo, _) = plan(&s, &mut u, &common(), &[(k.clone(), Wish::Be(false))], DAY);
        let late = [Err(No::Late("late".into()))];
        assert_eq!(settle(&s, &mut u, &todo, &late), [(k.clone(), Trouble::Refused("late".into()))]);
        // The page is read, and then it is done after all.
        assert!(!u.tidy(&s, DAY + 1));
        s.ask(&todo);
        let is = s.get(&k).unwrap();
        assert_eq!((is.on(), u.at(&k, is)), (Some(false), Back::Yes));
        // The other way round as well: what is put back late was still ours until then.
        let (todo, _) = plan(&s, &mut u, &common(), &[(k.clone(), Wish::Back)], 2 * DAY);
        settle(&s, &mut u, &todo, &late);
        assert_eq!(u.at(&k, is), Back::Yes);
        s.ask(&todo);
        assert!(u.tidy(&s, 3 * DAY) && u.is_empty());
        // And nobody waits for ever.
        let (todo, _) = plan(&s, &mut u, &common(), &[(k.clone(), Wish::Be(false))], 4 * DAY);
        settle(&s, &mut u, &todo, &late);
        assert!(u.tidy(&s, 4 * DAY + OPEN) && u.is_empty());
    }
    #[test]
    fn nobody_asks_for_what_was_uninstalled() {
        let all = common();
        let (mut s, mut u) = (asked_with(vec![]), Undo::default());
        go(&mut s, &mut u, &[(all[0].clone(), Wish::Be(false)), (all[2].clone(), Wish::Be(false))], 5);
        assert_eq!(u.common(&all), [all[0].clone(), all[2].clone()]);
        assert_eq!(u.common(&all[1..]), [all[2].clone()]);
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
            assert_eq!(now(&Program::new(&exe, ""), &all), is, "{exe}");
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
        // The same name in the lists for 32 and 64 bit, and in the folder.
        for name in ["Sound Driver", "snd"] {
            let mut all = vec![e(Place::AllRun, "snd", name), e(Place::AllRun32, "snd", name), e(Place::AllFolder, "snd.lnk", name), e(Place::Run, "snd", name)];
            arrange(&mut all);
            let mut names: Vec<_> = all.iter().filter(|e| !e.mine()).map(|e| e.name.clone()).collect();
            names.dedup();
            assert_eq!(names.len(), 3, "{names:?}");
        }
        assert!(!counts("Desktop.ini") && counts("desktop.ini.lnk"));
    }
}
