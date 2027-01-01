//! What Windows does for its maker and not for the person in front of it, and the switches against that.
//!
//! The list is part of the program, with the places and the values. What comes from a file can only name one of them, and a value this one may
//! have anyway.
use crate::orders::{Job, To};
use crate::startup::{Now, Running};
use serde::{Deserialize, Serialize};

/// One switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    EdgeBoost,
    EdgeBackground,
    StartTips,
    LockTips,
    Suggested,
    Web,
    AdId,
    Recall,
    Telemetry,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hive {
    /// This user.
    User,
    /// Everybody on this computer.
    Machine,
}
/// What the Windows here is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Windows {
    pub build: u32,
    pub rev: u32,
    pub edition: Edition,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edition {
    Home,
    Pro,
    /// Enterprise and Education, which may do a little more.
    Full,
}
impl Edition {
    /// By the name Windows has for it. One nobody knows gets the least.
    pub fn of(name: &str) -> Edition {
        let n = name.to_lowercase();
        let is = |all: &[&str]| all.iter().any(|a| n.starts_with(a));
        match () {
            _ if is(&["professional"]) => Edition::Pro,
            _ if is(&["enterprise", "education", "iotenterprise", "server"]) => Edition::Full,
            _ => Edition::Home,
        }
    }
}
/// Whether a switch does something in this Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Yes,
    /// Windows needs an update for it.
    Old,
    /// Not in this edition.
    Edition,
}

impl Id {
    pub const ALL: [Id; 9] = [Id::EdgeBoost, Id::EdgeBackground, Id::StartTips, Id::LockTips, Id::Suggested, Id::Web, Id::AdId, Id::Recall, Id::Telemetry];
    /// Its name in the saved file. Stays as it is for ever.
    pub fn word(self) -> &'static str {
        match self {
            Id::EdgeBoost => "edge-boost",
            Id::EdgeBackground => "edge-background",
            Id::StartTips => "start-tips",
            Id::LockTips => "lock-tips",
            Id::Suggested => "suggested",
            Id::Web => "web",
            Id::AdId => "ad-id",
            Id::Recall => "recall",
            Id::Telemetry => "telemetry",
        }
    }
    fn named(word: &str) -> Option<Id> {
        Id::ALL.into_iter().find(|i| i.word() == word)
    }
    /// Where it is: whose, the key and the name.
    pub fn place(self) -> (Hive, &'static str, &'static str) {
        use Hive::*;
        match self {
            Id::EdgeBoost => (Machine, r"SOFTWARE\Policies\Microsoft\Edge", "StartupBoostEnabled"),
            Id::EdgeBackground => (Machine, r"SOFTWARE\Policies\Microsoft\Edge", "BackgroundModeEnabled"),
            Id::StartTips => (User, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "Start_IrisRecommendations"),
            Id::LockTips => (User, r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "RotatingLockScreenOverlayEnabled"),
            Id::Suggested => (User, r"Software\Policies\Microsoft\Windows\CloudContent", "DisableThirdPartySuggestions"),
            Id::Web => (User, r"Software\Microsoft\Windows\CurrentVersion\SearchSettings", "IsWebSuggestionsEnabled"),
            Id::AdId => (User, r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", "Enabled"),
            Id::Recall => (User, r"SOFTWARE\Policies\Microsoft\Windows\WindowsAI", "DisableAIDataAnalysis"),
            Id::Telemetry => (Machine, r"SOFTWARE\Policies\Microsoft\Windows\DataCollection", "AllowTelemetry"),
        }
    }
    /// Policies are for administrators, those of the user as well.
    pub fn admin(self) -> bool {
        matches!(self, Id::EdgeBoost | Id::EdgeBackground | Id::Suggested | Id::Recall | Id::Telemetry)
    }
    /// The numbers it can have.
    pub fn allowed(self) -> &'static [u32] {
        if self == Id::Telemetry {
            &[0, 1, 2, 3]
        } else {
            &[0, 1]
        }
    }
    /// What Smooth writes.
    pub fn target(self, w: &Windows) -> u32 {
        match self {
            Id::Suggested | Id::Recall => 1,
            // Without Enterprise, Windows takes nothing for the least.
            Id::Telemetry if w.edition != Edition::Full => 1,
            _ => 0,
        }
    }
    /// What Smooth may have written, in whatever Windows.
    fn ours(self, n: u32) -> bool {
        [Edition::Home, Edition::Pro, Edition::Full].into_iter().any(|edition| self.target(&Windows { build: 0, rev: 0, edition }) == n)
    }
    fn done(self, n: u32, w: &Windows) -> bool {
        n == self.target(w) || self == Id::Telemetry && n < self.target(w)
    }
    pub fn fit(self, w: &Windows) -> Fit {
        let since = |build, rev| if (w.build, w.rev) >= (build, rev) { Fit::Yes } else { Fit::Old };
        match self {
            Id::Suggested | Id::Recall | Id::Telemetry if w.edition == Edition::Home => Fit::Edition,
            Id::Recall => since(26100, 3915),
            // The same update had the same number for both.
            Id::Web if w.build == 26200 => since(26200, 9278),
            Id::Web => since(26100, 9278),
            Id::StartTips => since(22000, 0),
            _ => Fit::Yes,
        }
    }
    /// It has to be asked about, because putting it back does not bring everything back.
    pub fn asks(self) -> bool {
        self == Id::Recall
    }
    /// It is about programs in the background; the rest is about advertising and data.
    pub fn background(self) -> bool {
        matches!(self, Id::EdgeBoost | Id::EdgeBackground)
    }
}

/// A value, or that there is none.
pub type Value = Option<u32>;
/// What is there now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    Is(Value),
    /// Something it should not be. Nobody touches that.
    Odd,
}
impl Kept {
    /// `number`: whether it is of the kind it should be.
    pub fn read(id: Id, number: bool, b: &[u8]) -> Kept {
        let n = b.try_into().ok().filter(|_| number).map(u32::from_le_bytes);
        n.filter(|n| id.allowed().contains(n)).map_or(Kept::Odd, |n| Kept::Is(Some(n)))
    }
}

/// One value to change, and what it has to be before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub id: Id,
    pub from: Value,
    pub to: Value,
    /// Its key was made for it here, and goes as well if nothing is left in it.
    pub clear: bool,
}
impl Change {
    /// Whether it is one Smooth could ever want: to what it writes, or back from there.
    fn fine(&self) -> bool {
        let known = |v: Value| v.is_none_or(|n| self.id.allowed().contains(&n));
        let ours = |v: Value| v.is_some_and(|n| self.id.ours(n));
        known(self.from) && known(self.to) && self.from != self.to && (ours(self.from) || ours(self.to))
    }
}
/// The same for the programs of Windows that do what needs an administrator. `user` is who Smooth runs as: with the password of somebody else
/// those programs run as that person, and "the current user" would be the wrong one.
pub fn job(c: &Change, user: &str) -> Option<Job> {
    let known = user.strip_prefix("S-1-").is_some_and(|s| !s.is_empty() && s.len() < 200 && s.bytes().all(|b| b.is_ascii_digit() || b == b'-'));
    let (hive, key, name) = c.id.place();
    let key = match hive {
        Hive::Machine => format!(r"HKLM\{key}"),
        Hive::User if known => format!(r"HKU\{user}\{key}"),
        Hive::User => return None,
    };
    (c.id.admin() && c.fine()).then(|| Job { key, name: name.into(), to: c.to.map_or(To::Nothing, To::Number), clear: c.clear && c.to.is_none() })
}

/// Where the values are. In the tests that is a list in memory.
pub trait Places {
    fn get(&self, id: Id) -> Result<Kept, String>;
    fn write(&mut self, id: Id, v: Value) -> Result<(), String>;
    /// Whether not even its key is there.
    fn bare(&self, id: Id) -> bool;
    /// Take its key out, if nothing is in it.
    fn clear(&mut self, id: Id);
}
/// The same with somebody to ask for what needs an administrator.
pub trait Store: Places {
    /// What is said about each of them, in the same order. Whether it was done is in the values.
    fn ask(&mut self, all: &[Change]) -> Vec<Result<(), No>>;
    /// What others have written while the last question was open. The program of Windows does not look, and has written over it.
    fn meanwhile(&self) -> Vec<(Id, Kept)> {
        vec![]
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum No {
    /// The person has said no.
    Declined,
    /// It was not done. Nobody may know why.
    Failed(String),
    /// Nobody waits for it any longer, but it may still be done.
    Late(String),
}
/// Change a value if it still is what it was.
pub fn carry(s: &mut impl Places, c: &Change) -> Result<(), Trouble> {
    if s.get(c.id).map_err(Trouble::Refused)? != Kept::Is(c.from) {
        return Err(Trouble::Elsewhere);
    }
    s.write(c.id, c.to).map_err(Trouble::Refused)?;
    if c.clear && c.to.is_none() {
        s.clear(c.id);
    }
    Ok(())
}

/// Reads from another one, and keeps what is changed to itself. For automatic checks.
pub struct Pretend<'a, S> {
    pub under: S,
    pub over: &'a mut Vec<(Id, Value)>,
}
impl<S: Places> Places for Pretend<'_, S> {
    fn get(&self, id: Id) -> Result<Kept, String> {
        self.over.iter().find(|o| o.0 == id).map_or_else(|| self.under.get(id), |o| Ok(Kept::Is(o.1)))
    }
    fn write(&mut self, id: Id, v: Value) -> Result<(), String> {
        self.over.retain(|o| o.0 != id);
        self.over.push((id, v));
        Ok(())
    }
    fn bare(&self, id: Id) -> bool {
        self.under.bare(id)
    }
    fn clear(&mut self, _: Id) {}
}
impl<S: Places> Store for Pretend<'_, S> {
    fn ask(&mut self, all: &[Change]) -> Vec<Result<(), No>> {
        all.iter().map(|c| carry(self, c).map_err(|_| No::Failed(String::new()))).collect()
    }
}

/// Why a switch is as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Not in this Windows.
    Unfit,
    Odd,
    /// What it was could not be written down, so nothing was changed.
    Unsaved(String),
    /// Windows did not do it, and what it says about that.
    Refused(String),
    /// Somebody else has changed it in the meantime.
    Elsewhere,
}
pub type Troubles = Vec<(Id, Trouble)>;

/// What a value was before it was changed here, and what was written then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Was {
    id: Id,
    was: Value,
    left: u32,
    /// Its key was not there either. Older versions did not write that down, and then it stays.
    made: bool,
    /// Somebody else has changed it since. That it is the same again later says nothing any more.
    over: bool,
    /// When this was written, in seconds since 1970, as long as it is open what comes of it.
    asked: u64,
}
/// A question of Windows is answered by then, or it was closed.
const OPEN: u64 = 600;
/// Everything that was changed here and can be put back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Undo(Vec<Was>);
/// The same as it is in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved(Vec<Line>);
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Line {
    id: String,
    was: Value,
    left: u32,
    #[serde(default)]
    made: bool,
    #[serde(default)]
    over: bool,
    #[serde(default)]
    asked: u64,
}
impl Saved {
    /// It comes from a file, and is believed no more than a stranger would be.
    pub fn checked(&self) -> Undo {
        let mut out: Vec<Was> = vec![];
        for l in &self.0 {
            let Some(id) = Id::named(&l.id) else { continue };
            let back = Change { id, from: Some(l.left), to: l.was, clear: false };
            if id.ours(l.left) && back.fine() && !out.iter().any(|o| o.id == id) {
                out.push(Was { id, was: l.was, left: l.left, made: l.made, over: l.over, asked: l.asked });
            }
        }
        Undo(out)
    }
}
impl Undo {
    pub fn saved(&self) -> Saved {
        Saved(self.0.iter().map(|w| Line { id: w.id.word().into(), was: w.was, left: w.left, made: w.made, over: w.over, asked: w.asked }).collect())
    }
    fn of(&self, id: Id) -> Option<&Was> {
        self.0.iter().find(|w| w.id == id)
    }
    fn drop(&mut self, id: Id) {
        self.0.retain(|w| w.id != id);
    }
    /// What was put back by somebody else is no longer ours, also if it is changed once more. Not while it is open what comes of a question.
    fn tidy(&mut self, s: &impl Places, now: u64) {
        self.0.retain_mut(|w| {
            let Ok(is) = s.get(w.id) else { return true };
            if now.abs_diff(w.asked) < OPEN {
                return true;
            }
            w.over |= is != Kept::Is(Some(w.left));
            is != Kept::Is(w.was)
        });
    }
}

/// What a switch shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    /// Smooth has changed it, and can put it back.
    On,
    /// Windows was set that way without Smooth.
    Already,
    /// The same, but it is not known any more whether that was Smooth.
    Unsure,
    /// Smooth had changed it, and somebody else has since.
    Overtaken,
    Odd,
    Unfit(Fit),
}
pub fn state(undo: &Undo, id: Id, is: Kept, w: &Windows) -> State {
    let Kept::Is(v) = is else { return State::Odd };
    let was = undo.of(id);
    match (was, id.fit(w)) {
        // That it can be put back counts more than anything.
        (Some(x), _) if v == Some(x.left) && !x.over => State::On,
        (_, fit @ (Fit::Old | Fit::Edition)) => State::Unfit(fit),
        _ if v.is_some_and(|n| id.done(n, w)) => State::Already,
        (Some(x), _) if v != x.was => State::Overtaken,
        _ => State::Off,
    }
}
/// How all of them are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// In their order.
    pub states: Vec<(Id, State)>,
    /// What was written down about them cannot be read, or not all of it, and some may have been changed here.
    pub lost: bool,
}
impl Look {
    /// Those that can be put back.
    pub fn changed(&self) -> Vec<Id> {
        self.states.iter().filter(|s| s.1 == State::On).map(|s| s.0).collect()
    }
}
/// Look at all of them, and forget what was put back without Smooth.
pub fn look(s: &impl Places, book: &mut impl Book, w: &Windows) -> Look {
    let (now, mut known) = (book.now(), None);
    // If it cannot be written down, it was read all the same.
    let _ = book.turn(&mut |undo| {
        undo.tidy(s, now);
        known = Some(undo.clone());
    });
    let (read, undo) = (known.is_some(), known.unwrap_or_default());
    let all = Id::ALL.map(|id| (id, s.get(id).unwrap_or(Kept::Odd)));
    // Changed as Smooth would do it, and nothing says by whom.
    let doubt = all.iter().any(|(id, is)| matches!(is, Kept::Is(Some(n)) if id.done(*n, w)) && undo.of(*id).is_none());
    let whole = read && !book.lost();
    if read && !whole && !doubt {
        book.forgive();
    }
    let show = |id, is| match state(&undo, id, is, w) {
        State::Already if !whole => State::Unsure,
        s => s,
    };
    Look { states: all.map(|(id, is)| (id, show(id, is))).into(), lost: !read || !whole && doubt }
}

/// Where it is written down how things were. Others may write there too, so it is read, changed and written in one go.
pub trait Book {
    /// An error without `f`: it cannot be read just now.
    fn turn(&mut self, f: &mut dyn FnMut(&mut Undo)) -> Result<(), String>;
    /// In seconds since 1970.
    fn now(&self) -> u64;
    /// Something in it was damaged, and is not in it any more.
    fn lost(&self) -> bool;
    /// That does not matter any longer.
    fn forgive(&mut self);
}
/// Switch some of them. First it is written down how they were, then they are changed, then it is looked what has become of them.
/// The question for an administrator comes once for all, and nobody has to wait for the book while it is open.
pub fn switch(s: &mut impl Store, book: &mut impl Book, w: &Windows, want: &[(Id, bool)]) -> Troubles {
    let mut bad: Troubles = vec![];
    let mut todo: Vec<Change> = vec![];
    let now = book.now();
    let plan = book.turn(&mut |undo| {
        (bad, todo) = (vec![], vec![]);
        undo.tidy(s, now);
        for (id, on) in want.iter().copied() {
            if todo.iter().any(|c| c.id == id) {
                continue;
            }
            match plan(s, undo, w, id, on, now) {
                Ok(c) => todo.extend(c),
                Err(e) => bad.push((id, e)),
            }
        }
    });
    if let Err(e) = plan {
        return want.iter().map(|x| (x.0, Trouble::Unsaved(e.clone()))).collect();
    }
    let (admin, own): (Vec<Change>, Vec<Change>) = todo.iter().partition(|c| c.id.admin());
    let mut said: Vec<(Id, Option<Trouble>)> = own.iter().filter_map(|c| Some((c.id, Some(carry(s, c).err()?)))).collect();
    let mut late: Vec<Id> = vec![];
    if !admin.is_empty() {
        for (c, r) in admin.iter().zip(s.ask(&admin)) {
            match r {
                Ok(()) => {}
                // Saying no is an answer and no mistake.
                Err(No::Declined) => said.push((c.id, None)),
                Err(No::Failed(e)) => said.extend((!e.is_empty()).then_some((c.id, Some(Trouble::Refused(e))))),
                Err(No::Late(e)) => {
                    late.push(c.id);
                    said.push((c.id, Some(Trouble::Refused(e))));
                }
            }
        }
    }
    let now: Vec<(Change, Option<Kept>)> = todo.iter().map(|c| (*c, s.get(c.id).ok())).collect();
    for (c, is) in &now {
        // Only what is there now counts, and not what anybody says about it.
        if *is != Some(Kept::Is(c.to)) {
            match said.iter().find(|x| x.0 == c.id) {
                Some((_, None)) => {}
                Some((_, Some(t))) => bad.push((c.id, t.clone())),
                None => bad.push((c.id, if *is == Some(Kept::Is(c.from)) { Trouble::Refused(String::new()) } else { Trouble::Elsewhere })),
            }
        }
    }
    let meanwhile = if admin.is_empty() { vec![] } else { s.meanwhile() };
    // If that cannot be written down, the next look sees that there is nothing to put back.
    let _ = book.turn(&mut |undo| {
        // What others have written in between is what there was before, and has to come back. If it was the same thing, it is theirs.
        for (id, v) in meanwhile.iter().filter_map(|(id, v)| if let Kept::Is(v) = v { Some((*id, *v)) } else { None }) {
            let ours = |x: &Was| x.id == id && admin.iter().any(|c| c.id == id && c.to == Some(x.left));
            undo.0.retain(|x| !ours(x) || v != Some(x.left));
            undo.0.iter_mut().filter(|x| ours(x) && v.is_none_or(|n| id.allowed().contains(&n))).for_each(|x| x.was = v);
        }
        // One that may still come is not forgotten.
        for (c, is) in now.iter().filter(|(c, is)| !late.contains(&c.id) || *is == Some(Kept::Is(c.to))) {
            undo.0.retain(|x| x.id != c.id || *is != Some(Kept::Is(x.was)));
            undo.0.iter_mut().filter(|x| x.id == c.id).for_each(|x| x.asked = 0);
        }
    });
    bad
}
fn plan(s: &impl Places, undo: &mut Undo, w: &Windows, id: Id, on: bool, now: u64) -> Result<Option<Change>, Trouble> {
    let Kept::Is(v) = s.get(id).map_err(Trouble::Refused)? else { return Err(Trouble::Odd) };
    let was = undo.of(id).copied();
    let mine = was.is_some_and(|x| v == Some(x.left) && !x.over);
    if !on {
        return match was {
            Some(x) if mine => Ok(Some(Change { id, from: v, to: x.was, clear: x.made && x.was.is_none() })),
            // Nothing to put back, or it is back already.
            Some(x) if v != x.was => Err(Trouble::Elsewhere),
            _ => Ok(None),
        };
    }
    if mine {
        return Ok(None);
    }
    if id.fit(w) != Fit::Yes {
        return Err(Trouble::Unfit);
    }
    if v.is_some_and(|n| id.done(n, w)) {
        return Ok(None);
    }
    let left = id.target(w);
    // Several are in one key, and whichever goes last takes it along.
    let made = s.bare(id) || undo.0.iter().any(|x| x.made && x.id.place().1 == id.place().1);
    undo.drop(id);
    undo.0.push(Was { id, was: v, left, made, over: false, asked: now });
    Ok(Some(Change { id, from: v, to: Some(left), clear: false }))
}

/// The apps of Windows that can be removed from that page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Extra {
    Widgets,
    Copilot,
    Teams,
    Clipchamp,
    News,
}
impl Extra {
    pub const ALL: [Extra; 5] = [Extra::Widgets, Extra::Copilot, Extra::Teams, Extra::Clipchamp, Extra::News];
    /// The family of its package, which is all that is ever looked for and removed.
    pub fn family(self) -> &'static str {
        match self {
            Extra::Widgets => "MicrosoftWindows.Client.WebExperience_cw5n1h2txyewy",
            Extra::Copilot => "Microsoft.Copilot_8wekyb3d8bbwe",
            Extra::Teams => "MSTeams_8wekyb3d8bbwe",
            Extra::Clipchamp => "Clipchamp.Clipchamp_yxz26nhyzhsrt",
            Extra::News => "Microsoft.BingNews_8wekyb3d8bbwe",
        }
    }
    /// Its page in the Store.
    pub fn store(self) -> String {
        let id = match self {
            Extra::Widgets => "9MSSGKG348SP",
            Extra::Copilot => "9NHT9RB2F4HD",
            Extra::Teams => "XP8BT8DW290MPQ",
            Extra::Clipchamp => "9P1J8S7CCWWT",
            Extra::News => "9WZDNCRFHVFW",
        };
        format!("ms-windows-store://pdp/?ProductId={id}")
    }
}
/// What the programs in these folders take.
pub fn takes(folders: &[&str], all: &[Running]) -> Now {
    let of: Vec<String> = folders.iter().map(|f| format!("{}\\", f.trim_end_matches('\\').to_lowercase())).filter(|f| f.len() > 1).collect();
    let inside = |r: &&Running| of.iter().any(|f| r.path.to_lowercase().starts_with(f));
    if of.is_empty() {
        Now::Unknown
    } else {
        Now::sum(all.iter().filter(inside))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orders::{self, play};
    use std::collections::HashMap;

    const PRO: Windows = Windows { build: 26200, rev: 9711, edition: Edition::Pro };
    const FULL: Windows = Windows { edition: Edition::Full, ..PRO };
    const ME: &str = "S-1-5-21-1-2-3-1001";
    const SYSTEM: &str = r"C:\Windows\system32";

    /// A registry in memory, with somebody at the question.
    #[derive(Default)]
    struct Fake {
        /// What others write while the question is open.
        theirs: Vec<(Id, Kept)>,
        at: HashMap<Id, Kept>,
        /// Windows does not let anybody write it.
        shut: Vec<Id>,
        /// Something puts it back at once.
        sticky: Vec<Id>,
        answer: Option<No>,
        asked: Vec<String>,
        /// What somebody else writes just before the question.
        meanwhile: Option<(Id, Kept)>,
        /// The keys that are not there.
        bare: Vec<&'static str>,
        /// What is done only after nobody waits any longer.
        slow: bool,
        late: Vec<Change>,
    }
    impl Fake {
        fn with(all: &[(Id, Kept)]) -> Fake {
            Fake { at: all.iter().copied().collect(), ..Default::default() }
        }
        fn is(&self, id: Id) -> Kept {
            self.at.get(&id).copied().unwrap_or(Kept::Is(None))
        }
        fn empty(&self, key: &str) -> bool {
            Id::ALL.into_iter().filter(|i| i.place().1 == key).all(|i| self.is(i) == Kept::Is(None))
        }
        /// `reg.exe`, with this registry.
        fn reg(&mut self, w: &[&str]) -> i32 {
            let key = w[1].strip_prefix(r"HKLM\").or(w[1].strip_prefix(&format!(r"HKU\{ME}\"))).unwrap();
            let id = |name: &str| Id::ALL.into_iter().find(|i| i.place().1 == key && i.place().2 == name).unwrap();
            match w {
                ["add", _, "/v", n, "/t", "REG_DWORD", "/d", d, "/f"] => self.write(id(n), Some(d.parse().unwrap())).is_err() as i32,
                ["delete", _, "/v", n, "/f"] => self.write(id(n), None).is_err() as i32,
                ["query", _, "/f", "*"] => self.empty(key) as i32,
                ["delete", _, "/f"] => {
                    assert!(self.empty(key), "{key} had something in it");
                    self.bare.push(Id::ALL.into_iter().map(|i| i.place().1).find(|k| *k == key).unwrap());
                    0
                }
                w => panic!("{w:?}"),
            }
        }
    }
    impl Places for Fake {
        fn get(&self, id: Id) -> Result<Kept, String> {
            Ok(self.is(id))
        }
        fn write(&mut self, id: Id, v: Value) -> Result<(), String> {
            if self.shut.contains(&id) {
                return Err("locked".into());
            }
            if !self.sticky.contains(&id) {
                self.at.insert(id, Kept::Is(v));
                self.bare.retain(|k| v.is_none() || *k != id.place().1);
            }
            Ok(())
        }
        fn bare(&self, id: Id) -> bool {
            self.bare.contains(&id.place().1)
        }
        fn clear(&mut self, id: Id) {
            if self.empty(id.place().1) {
                self.bare.push(id.place().1);
            }
        }
    }
    impl Store for Fake {
        fn ask(&mut self, all: &[Change]) -> Vec<Result<(), No>> {
            if let Some((id, k)) = self.meanwhile.take() {
                self.at.insert(id, k);
            }
            let jobs: Vec<_> = all.iter().map(|c| job(c, ME)).collect();
            let still: Vec<bool> = all.iter().map(|c| self.is(c.id) == Kept::Is(c.from)).collect();
            orders::ask(
                &jobs,
                SYSTEM,
                |i| still[i],
                |call, of| {
                    self.asked.push(call.args.clone());
                    if let Some(n) = self.answer.clone() {
                        return Err(n);
                    }
                    if self.slow {
                        self.late.extend(of.iter().map(|i| all[*i]));
                        return Err(No::Late("late".into()));
                    }
                    // What Windows does, with what Windows gets.
                    match play::run(call, SYSTEM, |w| self.reg(w)) {
                        0 if call.single => Ok(()),
                        _ => Err(No::Failed(String::new())),
                    }
                },
            )
        }
        fn meanwhile(&self) -> Vec<(Id, Kept)> {
            self.theirs.clone()
        }
    }
    #[test]
    fn what_was_changed_meanwhile_comes_back() {
        let id = Id::Telemetry;
        let left = id.target(&PRO);
        let other = id.allowed().iter().copied().find(|n| *n != left && *n != 3).unwrap();
        for (theirs, back) in [(Some(other), Kept::Is(Some(other))), (None, Kept::Is(None)), (Some(left), Kept::Is(Some(left))), (Some(77), Kept::Is(Some(3)))] {
            let (mut f, mut b) = (Fake::default(), Shelf::default());
            f.at.insert(id, Kept::Is(Some(3)));
            f.theirs = vec![(id, Kept::Is(theirs))];
            assert_eq!(switch(&mut f, &mut b, &PRO, &[(id, true)]), []);
            assert_eq!(f.is(id), Kept::Is(Some(left)));
            f.theirs.clear();
            assert_eq!(switch(&mut f, &mut b, &PRO, &[(id, false)]), []);
            assert_eq!(f.is(id), back, "{theirs:?}");
        }
    }
    struct Shelf {
        text: String,
        broken: bool,
        /// Something was damaged.
        lost: bool,
        turns: usize,
        now: u64,
    }
    impl Default for Shelf {
        fn default() -> Shelf {
            Shelf { text: String::new(), broken: false, lost: false, turns: 0, now: 1_000_000 }
        }
    }
    impl Shelf {
        fn undo(&self) -> Undo {
            serde_json::from_str::<Saved>(&self.text).unwrap_or_default().checked()
        }
    }
    impl Book for Shelf {
        fn turn(&mut self, f: &mut dyn FnMut(&mut Undo)) -> Result<(), String> {
            self.turns += 1;
            if self.broken {
                return Err("full".into());
            }
            let mut u = self.undo();
            f(&mut u);
            self.text = serde_json::to_string(&u.saved()).unwrap();
            Ok(())
        }
        fn now(&self) -> u64 {
            self.now
        }
        fn lost(&self) -> bool {
            self.lost
        }
        fn forgive(&mut self) {
            self.lost = false;
        }
    }
    fn look(f: &Fake, b: &Shelf, w: &Windows, id: Id) -> State {
        state(&b.undo(), id, f.is(id), w)
    }
    fn changed(f: &Fake, b: &mut Shelf) -> Vec<Id> {
        super::look(f, b, &PRO).changed()
    }

    #[test]
    fn every_switch_goes_on_and_back_to_exactly_what_was() {
        for w in [PRO, FULL] {
            for id in Id::ALL {
                let none = [Kept::Is(None)];
                for was in id.allowed().iter().map(|n| Kept::Is(Some(*n))).chain(none) {
                    let (mut f, mut b) = (Fake::with(&[(id, was)]), Shelf::default());
                    let target = Kept::Is(Some(id.target(&w)));
                    let already = matches!(was, Kept::Is(Some(n)) if id.done(n, &w));
                    assert_eq!(look(&f, &b, &w, id), if already { State::Already } else { State::Off });
                    assert_eq!(switch(&mut f, &mut b, &w, &[(id, true)]), []);
                    if already {
                        // Smooth has not changed it, so there is nothing of it to put back.
                        assert_eq!((f.is(id), look(&f, &b, &w, id)), (was, State::Already));
                        assert_eq!(switch(&mut f, &mut b, &w, &[(id, false)]), []);
                        assert_eq!(f.is(id), was);
                        continue;
                    }
                    assert_eq!((f.is(id), look(&f, &b, &w, id)), (target, State::On), "{id:?} {was:?}");
                    assert_eq!(f.asked.len(), id.admin() as usize);
                    // Once more changes nothing, and what was is not forgotten.
                    assert_eq!(switch(&mut f, &mut b, &w, &[(id, true)]), []);
                    assert_eq!(changed(&f, &mut b), [id]);
                    assert_eq!(switch(&mut f, &mut b, &w, &[(id, false)]), []);
                    assert_eq!((f.is(id), look(&f, &b, &w, id)), (was, State::Off), "{id:?} {was:?}");
                    assert_eq!(b.undo(), Undo::default());
                }
            }
        }
    }
    #[test]
    fn nothing_is_changed_that_could_not_be_put_back() {
        // The book is shut.
        let (mut f, mut b) = (Fake::default(), Shelf { broken: true, ..Default::default() });
        assert_eq!(switch(&mut f, &mut b, &PRO, &[(Id::AdId, true), (Id::Recall, true)]), [(Id::AdId, Trouble::Unsaved("full".into())), (Id::Recall, Trouble::Unsaved("full".into()))]);
        assert!(f.at.is_empty() && f.asked.is_empty());
        // Something nobody understands.
        for odd in [Kept::read(Id::Web, false, &[0; 4]), Kept::read(Id::Web, true, &[7, 0, 0, 0]), Kept::read(Id::Web, true, &[1, 0]), Kept::read(Id::Web, true, &[])] {
            assert_eq!(odd, Kept::Odd);
            let (mut f, mut b) = (Fake::with(&[(Id::Web, odd)]), Shelf::default());
            assert_eq!(look(&f, &b, &PRO, Id::Web), State::Odd);
            assert_eq!(switch(&mut f, &mut b, &PRO, &[(Id::Web, true)]), [(Id::Web, Trouble::Odd)]);
            assert_eq!(f.is(Id::Web), Kept::Odd);
        }
        assert_eq!(Kept::read(Id::Web, true, &[1, 0, 0, 0]), Kept::Is(Some(1)));
    }
    #[test]
    fn what_windows_refuses_is_told_and_leaves_no_trace() {
        for id in [Id::AdId, Id::Telemetry] {
            let (mut f, mut b) = (Fake { shut: vec![id], ..Default::default() }, Shelf::default());
            let said = if id.admin() { String::new() } else { "locked".into() };
            assert_eq!(switch(&mut f, &mut b, &PRO, &[(id, true)]), [(id, Trouble::Refused(said))]);
            assert_eq!((look(&f, &b, &PRO, id), b.undo()), (State::Off, Undo::default()));
            // Written, and thrown back at once.
            let (mut f, mut b) = (Fake { sticky: vec![id], ..Default::default() }, Shelf::default());
            assert_eq!(switch(&mut f, &mut b, &PRO, &[(id, true)]), [(id, Trouble::Refused(String::new()))]);
            assert_eq!(b.undo(), Undo::default());
            // Putting it back is refused: it stays on, and can be tried again.
            let (mut f, mut b) = (Fake::default(), Shelf::default());
            switch(&mut f, &mut b, &PRO, &[(id, true)]);
            f.shut.push(id);
            assert_eq!(switch(&mut f, &mut b, &PRO, &[(id, false)]).len(), 1);
            assert_eq!(look(&f, &b, &PRO, id), State::On);
            f.shut.clear();
            assert_eq!(switch(&mut f, &mut b, &PRO, &[(id, false)]), []);
            assert_eq!(f.is(id), Kept::Is(None));
        }
    }
    #[test]
    fn saying_no_is_no_mistake() {
        let (mut f, mut b) = (Fake { answer: Some(No::Declined), ..Default::default() }, Shelf::default());
        assert_eq!(switch(&mut f, &mut b, &PRO, &[(Id::EdgeBoost, true), (Id::AdId, true)]), []);
        assert_eq!((look(&f, &b, &PRO, Id::EdgeBoost), look(&f, &b, &PRO, Id::AdId)), (State::Off, State::On));
        f.answer = Some(No::Failed("gone".into()));
        assert_eq!(switch(&mut f, &mut b, &PRO, &[(Id::EdgeBoost, true)]), [(Id::EdgeBoost, Trouble::Refused("gone".into()))]);
        assert_eq!(b.undo().0.len(), 1);
        // No to putting it back: it is still on.
        f.answer = None;
        switch(&mut f, &mut b, &PRO, &[(Id::EdgeBoost, true)]);
        f.answer = Some(No::Declined);
        assert_eq!(switch(&mut f, &mut b, &PRO, &[(Id::EdgeBoost, false)]), []);
        assert_eq!(look(&f, &b, &PRO, Id::EdgeBoost), State::On);
    }
    #[test]
    fn what_somebody_else_has_set_stays() {
        let id = Id::Telemetry;
        let (mut f, mut b) = (Fake::with(&[(id, Kept::Is(Some(3)))]), Shelf::default());
        switch(&mut f, &mut b, &PRO, &[(id, true)]);
        f.at.insert(id, Kept::Is(Some(2)));
        assert_eq!(look(&f, &b, &PRO, id), State::Overtaken);
        assert_eq!(switch(&mut f, &mut b, &PRO, &[(id, false)]), [(id, Trouble::Elsewhere)]);
        assert_eq!((f.is(id), changed(&f, &mut b)), (Kept::Is(Some(2)), vec![]));
        // Switched on again, it starts from there.
        assert_eq!(switch(&mut f, &mut b, &PRO, &[(id, true)]), []);
        assert_eq!(switch(&mut f, &mut b, &PRO, &[(id, false)]), []);
        assert_eq!(f.is(id), Kept::Is(Some(2)));
        // Or they come just before the question.
        f.meanwhile = Some((id, Kept::Is(None)));
        assert_eq!(switch(&mut f, &mut b, &PRO, &[(id, true)]), [(id, Trouble::Elsewhere)]);
        assert_eq!(f.is(id), Kept::Is(None));
        assert_ne!(look(&f, &b, &PRO, id), State::On);
    }
    #[test]
    fn all_go_back_with_one_question() {
        let (mut f, mut b) = (Fake::with(&[(Id::LockTips, Kept::Is(Some(1))), (Id::EdgeBoost, Kept::Is(Some(1)))]), Shelf::default());
        let before = f.at.clone();
        let all = |on| Id::ALL.map(|id| (id, on));
        assert_eq!(switch(&mut f, &mut b, &PRO, &all(true)), []);
        assert_eq!((f.asked.len(), changed(&f, &mut b).len()), (1, 9));
        f.shut.push(Id::StartTips);
        assert_eq!(switch(&mut f, &mut b, &PRO, &all(false)), [(Id::StartTips, Trouble::Refused("locked".into()))]);
        assert_eq!((f.asked.len(), changed(&f, &mut b)), (2, vec![Id::StartTips]));
        for id in Id::ALL.into_iter().filter(|i| *i != Id::StartTips) {
            assert_eq!(f.is(id), before.get(&id).copied().unwrap_or(Kept::Is(None)), "{id:?}");
        }
        // Named twice, only the first counts.
        f.shut.clear();
        assert_eq!(switch(&mut f, &mut b, &PRO, &[(Id::StartTips, false), (Id::StartTips, true)]), []);
        assert_eq!(f.is(Id::StartTips), Kept::Is(None));
    }
    #[test]
    fn a_forged_file_names_only_what_may_be() {
        let read = |s: &str| serde_json::from_str::<Saved>(s).unwrap_or_default().checked();
        let good = r#"[{"id":"telemetry","was":3,"left":1},{"id":"ad-id","was":null,"left":0}]"#;
        assert_eq!(read(good).0.len(), 2);
        assert_eq!(read(&serde_json::to_string(&read(good).saved()).unwrap()), read(good));
        for bad in [
            r#"[{"id":"defender","was":1,"left":0}]"#,
            r#"[{"id":"SOFTWARE\\Policies\\Microsoft\\Windows Defender","was":1,"left":0}]"#,
            r#"[{"id":"telemetry","was":4,"left":1}]"#,
            r#"[{"id":"telemetry","was":1,"left":3}]"#,
            r#"[{"id":"telemetry","was":1,"left":1}]"#,
            r#"[{"id":"web","was":4294967295,"left":0}]"#,
            r#"[{"id":"web","was":null,"left":1}]"#,
            r#"[{"id":"web","was":"1","left":0}]"#,
            r#"[{"id":"web","was":-1,"left":0}]"#,
            r#"{"id":"web"}"#,
            "[[[",
            "",
        ] {
            assert_eq!(read(bad), Undo::default(), "{bad}");
        }
        let twice = read(r#"[{"id":"web","was":1,"left":0},{"id":"nobody","was":1,"left":0},{"id":"web","was":null,"left":0}]"#);
        assert_eq!(twice.0, [Was { id: Id::Web, was: Some(1), left: 0, made: false, over: false, asked: 0 }]);
        // A true entry, but Windows is not that way: nothing is put back.
        let (mut f, mut b) = (Fake::with(&[(Id::Web, Kept::Is(Some(1)))]), Shelf { text: r#"[{"id":"web","was":null,"left":0}]"#.into(), ..Default::default() });
        assert_eq!(switch(&mut f, &mut b, &PRO, &[(Id::Web, false)]), [(Id::Web, Trouble::Elsewhere)]);
        assert_eq!(f.is(Id::Web), Kept::Is(Some(1)));
    }
    /// Every change there can be, by hand.
    fn every() -> Vec<Change> {
        let values = |id: Id| std::iter::once(None).chain(id.allowed().iter().map(|n| Some(*n))).collect::<Vec<_>>();
        let pairs = |id: Id| values(id).into_iter().flat_map(move |from| values(id).into_iter().map(move |to| Change { id, from, to, clear: false }));
        Id::ALL.into_iter().flat_map(pairs).filter(Change::fine).collect()
    }
    #[test]
    fn what_windows_is_told_is_of_the_list() {
        let (admin, own): (Vec<Change>, Vec<Change>) = every().into_iter().partition(|c| c.id.admin());
        // Four with two numbers: to the target from two others, and back. Telemetry has two targets among four numbers.
        assert_eq!(admin.len(), 4 * 4 + 14);
        for c in &admin {
            let call = orders::calls(&[job(c, ME).unwrap()], SYSTEM).remove(0);
            let (hive, key, name) = c.id.place();
            let key = if hive == Hive::Machine { format!(r"HKLM\{key}") } else { format!(r"HKU\{ME}\{key}") };
            play::run(&call, SYSTEM, |w| {
                match c.to {
                    Some(n) => assert_eq!(w, ["add", &key, "/v", name, "/t", "REG_DWORD", "/d", &n.to_string(), "/f"]),
                    None => assert_eq!(w, ["delete", &key, "/v", name, "/f"]),
                }
                0
            });
        }
        // What the person may change needs nobody, and what makes no sense is not asked for.
        assert!(own.iter().all(|c| job(c, ME).is_none()));
        for (from, to) in [(None, None), (None, Some(1)), (Some(0), Some(0)), (None, Some(7))] {
            assert_eq!(job(&Change { id: Id::EdgeBoost, from, to, clear: false }, ME), None);
        }
        // Nobody knows who that is.
        for who in ["", "S-1-", r"S-1-5\..", "S-1-5-21 /f", ".DEFAULT", "S-1-5-21-1_Classes"] {
            let c = |id| Change { id, from: None, to: Some(id.target(&PRO)), clear: false };
            assert!(job(&c(Id::Recall), who).is_none() && job(&c(Id::EdgeBoost), who).is_some(), "{who}");
        }
    }
    #[test]
    fn only_what_is_still_so_is_changed() {
        let c = Change { id: Id::EdgeBoost, from: None, to: Some(0), clear: false };
        for now in [Kept::Is(Some(1)), Kept::Is(Some(0)), Kept::Odd] {
            let mut f = Fake::with(&[(c.id, now)]);
            assert_eq!((carry(&mut f, &c), f.is(c.id)), (Err(Trouble::Elsewhere), now));
        }
        let mut f = Fake::default();
        assert_eq!((carry(&mut f, &c), f.is(c.id)), (Ok(()), Kept::Is(Some(0))));
    }
    #[test]
    fn what_fits_which_windows() {
        let at = |build, rev, edition| Windows { build, rev, edition };
        assert_eq!(Id::Web.fit(&PRO), Fit::Yes);
        for (b, r, f) in [(26100, 9277, Fit::Old), (26100, 9278, Fit::Yes), (26200, 9168, Fit::Old), (26200, 9278, Fit::Yes), (26300, 1, Fit::Yes), (22631, 9999, Fit::Old)] {
            assert_eq!(Id::Web.fit(&at(b, r, Edition::Home)), f, "{b}.{r}");
        }
        assert_eq!((Id::Recall.fit(&at(26100, 3900, Edition::Pro)), Id::Recall.fit(&at(26200, 1, Edition::Pro))), (Fit::Old, Fit::Yes));
        let home = at(26200, 9711, Edition::Home);
        let not: Vec<Id> = Id::ALL.into_iter().filter(|i| i.fit(&home) != Fit::Yes).collect();
        assert_eq!(not, [Id::Suggested, Id::Recall, Id::Telemetry]);
        let (mut f, mut b) = (Fake::default(), Shelf::default());
        assert_eq!(switch(&mut f, &mut b, &home, &[(Id::Telemetry, true)]), [(Id::Telemetry, Trouble::Unfit)]);
        assert!(f.at.is_empty());
        // Changed here, and then the edition was: it can still be put back.
        switch(&mut f, &mut b, &FULL, &[(Id::Telemetry, true)]);
        assert_eq!((f.is(Id::Telemetry), look(&f, &b, &home, Id::Telemetry)), (Kept::Is(Some(0)), State::On));
        assert_eq!(switch(&mut f, &mut b, &home, &[(Id::Telemetry, false)]), []);
        assert_eq!(f.is(Id::Telemetry), Kept::Is(None));
        // Off is off where nothing may be off: 0 counts as the least there.
        assert_eq!((Id::Telemetry.target(&PRO), Id::Telemetry.target(&FULL)), (1, 0));
        for (n, e) in [
            ("Core", Edition::Home),
            ("CoreSingleLanguage", Edition::Home),
            ("Professional", Edition::Pro),
            ("ProfessionalEducation", Edition::Pro),
            ("Enterprise", Edition::Full),
            ("Education", Edition::Full),
            ("", Edition::Home),
            ("Cloud", Edition::Home),
        ] {
            assert_eq!(Edition::of(n), e, "{n}");
        }
    }
    #[test]
    fn the_list_leaves_alone_what_must_be_left_alone() {
        const NEVER: [&str; 12] = ["defender", "windowsupdate", "deviceguard", "hypervisor", "windows search", "windowsstore", "webview", "edgeupdate", "services", "drivers", "run", "winlogon"];
        for id in Id::ALL {
            let (hive, key, name) = id.place();
            assert!(key.to_lowercase().starts_with(r"software\") && !key.ends_with('\\'));
            assert!(key.to_lowercase().split('\\').all(|p| !NEVER.contains(&p)), "{key}");
            // For everybody means for an administrator, and so do policies.
            assert_eq!(id.admin(), hive == Hive::Machine || key.to_lowercase().contains(r"\policies\"), "{name}");
            assert_eq!(Id::named(id.word()), Some(id));
            assert!(id.allowed().contains(&id.target(&PRO)) && id.allowed().contains(&id.target(&FULL)));
        }
        let mut places: Vec<_> = Id::ALL.iter().map(|i| (i.place().1, i.place().2)).collect();
        places.sort();
        places.dedup();
        assert_eq!(places.len(), Id::ALL.len());
    }
    #[test]
    fn a_rehearsal_changes_nothing_below() {
        let mut over = vec![];
        let mut b = Shelf::default();
        let mut p = Pretend { under: Fake::with(&[(Id::AdId, Kept::Is(Some(1)))]), over: &mut over };
        assert_eq!(switch(&mut p, &mut b, &PRO, &[(Id::AdId, true), (Id::Recall, true)]), []);
        assert_eq!((p.get(Id::AdId), p.get(Id::Recall)), (Ok(Kept::Is(Some(0))), Ok(Kept::Is(Some(1)))));
        assert_eq!((p.under.is(Id::AdId), p.under.asked.len()), (Kept::Is(Some(1)), 0));
        assert_eq!(switch(&mut p, &mut b, &PRO, &[(Id::AdId, false), (Id::Recall, false)]), []);
        assert_eq!((p.get(Id::AdId), p.get(Id::Recall)), (Ok(Kept::Is(Some(1))), Ok(Kept::Is(None))));
    }
    #[test]
    fn what_was_put_back_elsewhere_is_not_ours_any_more() {
        // On here, off again in the settings of Windows, and on there: that is what the person has chosen by now.
        for (id, was, other) in [(Id::AdId, Some(1), None), (Id::EdgeBoost, None, None), (Id::AdId, Some(1), Some(Kept::Is(None))), (Id::EdgeBoost, None, Some(Kept::Odd))] {
            let (mut f, mut b) = (Fake::with(&[(id, Kept::Is(was))]), Shelf::default());
            switch(&mut f, &mut b, &PRO, &[(id, true)]);
            assert_eq!(changed(&f, &mut b), [id]);
            f.at.insert(id, other.unwrap_or(Kept::Is(was)));
            assert_eq!(changed(&f, &mut b), []);
            f.at.insert(id, Kept::Is(Some(0)));
            assert_eq!(super::look(&f, &mut b, &PRO).states.iter().find(|s| s.0 == id).unwrap().1, State::Already);
            assert_eq!(changed(&f, &mut b), []);
            switch(&mut f, &mut b, &PRO, &[(id, false)]);
            assert_eq!(f.is(id), Kept::Is(Some(0)));
        }
    }
    #[test]
    fn an_open_question_is_not_forgotten() {
        let id = Id::EdgeBoost;
        let (mut f, mut b) = (Fake { slow: true, ..Default::default() }, Shelf::default());
        assert_eq!(switch(&mut f, &mut b, &PRO, &[(id, true)]), [(id, Trouble::Refused("late".into()))]);
        // The page is read, also by the other copy of Smooth, and then it is done after all.
        assert_eq!(changed(&f, &mut b), []);
        for c in std::mem::take(&mut f.late) {
            carry(&mut f, &c).unwrap();
        }
        assert_eq!(changed(&f, &mut b), [id]);
        f.slow = false;
        assert_eq!((switch(&mut f, &mut b, &PRO, &[(id, false)]), f.is(id), b.undo()), (vec![], Kept::Is(None), Undo::default()));
        // If nothing ever comes of it, it is no longer waited for, and what a company sets later is not ours.
        f.slow = true;
        switch(&mut f, &mut b, &PRO, &[(id, true)]);
        b.now += OPEN;
        assert_eq!((changed(&f, &mut b), b.undo()), (vec![], Undo::default()));
        // Putting it back can be late as well.
        (f.slow, f.late) = (false, vec![]);
        switch(&mut f, &mut b, &PRO, &[(id, true)]);
        f.slow = true;
        switch(&mut f, &mut b, &PRO, &[(id, false)]);
        assert_eq!(changed(&f, &mut b), [id]);
        f.at.insert(id, Kept::Is(None));
        b.now += OPEN;
        assert_eq!((changed(&f, &mut b), b.undo()), (vec![], Undo::default()));
    }
    #[test]
    fn what_is_not_known_is_not_claimed() {
        let (mut f, mut b) = (Fake::default(), Shelf::default());
        switch(&mut f, &mut b, &PRO, &[(Id::AdId, true), (Id::EdgeBoost, true)]);
        let of = |l: &Look, id| l.states.iter().find(|s| s.0 == id).unwrap().1;
        // It cannot be read just now.
        b.broken = true;
        let l = super::look(&f, &mut b, &PRO);
        assert_eq!((of(&l, Id::AdId), of(&l, Id::EdgeBoost), of(&l, Id::Web), l.lost), (State::Unsure, State::Unsure, State::Off, true));
        b.broken = false;
        let l = super::look(&f, &mut b, &PRO);
        assert_eq!((l.changed().len(), l.lost), (2, false));
        // It was damaged, and is empty now. What is changed from then on is known.
        (b.text, b.lost) = (String::new(), true);
        switch(&mut f, &mut b, &PRO, &[(Id::Recall, true)]);
        let l = super::look(&f, &mut b, &PRO);
        assert_eq!((of(&l, Id::AdId), of(&l, Id::Recall), l.lost, b.lost), (State::Unsure, State::On, true, true));
        // Once there is nothing left that could have been changed here, it does not matter any more.
        f.at.insert(Id::AdId, Kept::Is(Some(1)));
        f.at.insert(Id::EdgeBoost, Kept::Is(None));
        let l = super::look(&f, &mut b, &PRO);
        assert_eq!((of(&l, Id::AdId), of(&l, Id::Recall), l.lost, b.lost), (State::Off, State::On, false, false));
    }
    #[test]
    fn a_key_that_was_made_goes_again() {
        let edge = Id::EdgeBoost.place().1;
        for ids in [vec![Id::EdgeBoost], vec![Id::EdgeBoost, Id::EdgeBackground], vec![Id::EdgeBackground, Id::EdgeBoost]] {
            let (mut f, mut b) = (Fake { bare: vec![edge, Id::Recall.place().1], ..Default::default() }, Shelf::default());
            // One after the other, and back together or in turn.
            for together in [true, false] {
                ids.iter().for_each(|i| assert_eq!(switch(&mut f, &mut b, &PRO, &[(*i, true)]), []));
                assert!(!f.bare(Id::EdgeBoost));
                if together {
                    assert_eq!(switch(&mut f, &mut b, &PRO, &ids.iter().map(|i| (*i, false)).collect::<Vec<_>>()), []);
                } else {
                    ids.iter().for_each(|i| assert_eq!(switch(&mut f, &mut b, &PRO, &[(*i, false)]), []));
                }
                assert!(f.bare(Id::EdgeBoost) && f.bare(Id::Recall), "{ids:?}");
            }
            // Somebody else has put something there since.
            switch(&mut f, &mut b, &PRO, &[(Id::EdgeBoost, true)]);
            f.at.insert(Id::EdgeBackground, Kept::Is(Some(1)));
            switch(&mut f, &mut b, &PRO, &[(Id::EdgeBoost, false)]);
            assert!(!f.bare(Id::EdgeBoost));
        }
        // It was there before, or an older version did not write down whether it was.
        let (mut f, mut b) = (Fake::default(), Shelf::default());
        switch(&mut f, &mut b, &PRO, &[(Id::EdgeBoost, true)]);
        switch(&mut f, &mut b, &PRO, &[(Id::EdgeBoost, false)]);
        assert!(!f.bare(Id::EdgeBoost));
        let (mut f, mut b) = (Fake::with(&[(Id::EdgeBoost, Kept::Is(Some(0)))]), Shelf { text: r#"[{"id":"edge-boost","was":null,"left":0}]"#.into(), ..Default::default() });
        assert_eq!(switch(&mut f, &mut b, &PRO, &[(Id::EdgeBoost, false)]), []);
        assert!(f.is(Id::EdgeBoost) == Kept::Is(None) && !f.bare(Id::EdgeBoost));
        // The same for what the person may change.
        let (mut f, mut b) = (Fake { bare: vec![Id::AdId.place().1], ..Default::default() }, Shelf::default());
        switch(&mut f, &mut b, &PRO, &[(Id::AdId, true)]);
        switch(&mut f, &mut b, &PRO, &[(Id::AdId, false)]);
        assert!(f.bare(Id::AdId) && f.asked.is_empty());
    }
    #[test]
    fn nobody_waits_for_the_book_while_the_question_is_open() {
        let (mut f, mut b) = (Fake::default(), Shelf::default());
        switch(&mut f, &mut b, &PRO, &[(Id::Recall, true)]);
        assert_eq!(b.turns, 2);
    }
    #[test]
    fn what_an_app_takes() {
        use crate::startup::Running;
        let r = |path: &str, memory| Running { file: String::new(), path: path.into(), memory };
        let all = [r(r"C:\Apps\Tide_1\a.exe", Some(5)), r(r"c:\apps\tide_1\sub\b.exe", Some(7)), r(r"C:\Apps\Tide_10\c.exe", Some(100)), r(r"C:\Apps\Pier\d.exe", None), r("", Some(1))];
        assert_eq!(takes(&[r"C:\Apps\Tide_1"], &all), Now::Takes(12));
        assert_eq!(takes(&[r"C:\Apps\Tide_1\", r"C:\Apps\Tide_10"], &all), Now::Takes(112));
        // One that runs, and does not say what it takes, is not one that does not run.
        assert_eq!((takes(&[r"C:\Apps\Pier"], &all), takes(&[r"C:\Apps\Sand"], &all), takes(&[""], &all)), (Now::Unknown, Now::Stopped, Now::Unknown));
        for e in Extra::ALL {
            assert!(e.family().split_once('_').is_some_and(|p| !p.0.is_empty() && p.1.len() == 13), "{e:?}");
            assert!(e.store().rsplit('=').next().unwrap().chars().all(|c| c.is_ascii_alphanumeric()));
        }
    }
}
