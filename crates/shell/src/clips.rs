//! What was copied: keeping it, choosing from it, putting it where the user was writing, and offering
//! a screenshot in the pill.
use crate::app::{App, Tick};
use crate::icons::BIG;
use crate::input::Grab;
use crate::jobs::{self, Copied, Looks};
use crate::kept;
use crate::overlay::Slot;
use crate::pictures;
use crate::sheet::{self, Ready};
use crate::state::*;
use crate::surface::Place;
use crate::take::{self, Load};
use crate::ui::Ui;
use crate::views::{clips, topic};
use crate::win::{self, Call, Role};
use smooth_compose::Bitmap;
use smooth_core::clean::How;
use smooth_core::config::Island;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_core::rich::{Change, Not};
use smooth_core::stash::{is_shot, own_picture, Lost, Picture, Sort, Stash, StashKind};
use smooth_platform::image::Pixels;
use smooth_platform::{apps, clipboard, keys, util, vault, wins};
use std::rc::Rc;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Where versions before 0.7 kept copied pictures.
fn plain_pictures() -> std::path::PathBuf {
    util::data_dir().join("stash")
}
/// Whether a file is in that folder. A way that goes back up may lead anywhere.
fn inside(p: &std::path::Path, dir: &std::path::Path) -> bool {
    p.starts_with(dir) && !p.components().any(|c| c == std::path::Component::ParentDir)
}
enum Out {
    /// Into that window.
    Paste(isize),
    /// Only to the clipboard: its number if it is in the list, and what was open.
    Copy(Option<u64>, Option<What>),
}
/// On its way to where the user was writing, or only to the clipboard.
pub struct Pasting {
    what: Option<StashKind>,
    /// Its own looks, which are being read. Nobody else gets them.
    looks: Option<Receiver<Option<String>>>,
    to: Out,
    since: Instant,
    /// Since when that window has the keyboard.
    there: Option<Instant>,
}
/// On the pointer, on its way into another program.
pub struct Taking {
    id: u64,
    /// What hangs on the pointer, and how large.
    look: Rc<Bitmap>,
    pub size: (f32, f32),
    /// The picture itself, if it is one.
    face: Option<Rc<Bitmap>>,
    pub at: (i32, i32),
    when: Instant,
    /// How fast it goes to the right, in pixels a second, and how far it leans for that.
    speed: f32,
    lean: f32,
}
/// A picture that is about to fly into the pill, and from where.
pub struct Flight {
    pub picture: Rc<Bitmap>,
    pub at: (i32, i32),
    pub width: f32,
    /// It has not been seen yet.
    pub fresh: bool,
}
/// Looks that take longer than that are left out.
const PATIENCE: Duration = Duration::from_secs(6);
/// What was copied a moment ago gets so much time to be read before something else takes its place.
const FIRST: Duration = Duration::from_millis(300);
/// The looks that go with a text. `None`: they are still being read.
fn looks_there(r: &Option<Receiver<Option<String>>>, waited: Duration) -> Option<Option<String>> {
    match r.as_ref().map(Receiver::try_recv) {
        Some(Ok(h)) => Some(h),
        Some(Err(TryRecvError::Empty)) if waited < PATIENCE => None,
        _ => Some(None),
    }
}
/// How long a screenshot stays after somebody looked at it, and after a drag that came to nothing.
const LINGER: Duration = Duration::from_millis(2500);
const AGAIN: Duration = Duration::from_secs(5);
/// The Snipping Tool tells about its screenshot too.
const SNIPPING: &str = "Microsoft.ScreenSketch_";
/// How many large pictures stay in memory while the list is open.
const LARGE: usize = 12;

/// What the floating clipboard has the bar do: with a picture, because it is the bar that lends it to other programs, and with
/// the order of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    Open,
    Draw,
    Words,
    Save,
    /// It was copied again, whatever it is, and comes first now.
    Again,
    /// Somebody has drawn on it after it was dragged out of there.
    Drawn,
    AllWords,
    /// Write a snippet, a new one if there is no number.
    Snippet,
}
impl Use {
    const ALL: [Use; 8] = [Use::Open, Use::Draw, Use::Words, Use::Save, Use::Again, Use::Drawn, Use::AllWords, Use::Snippet];
    /// As one number together with that of the picture.
    fn with(self, id: u64) -> usize {
        id as usize * Self::ALL.len() + self as usize
    }
    fn of(n: usize) -> (Use, u64) {
        (Self::ALL[n % Self::ALL.len()], (n / Self::ALL.len()) as u64)
    }
}

/// How it went to read the words in a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    Copied,
    /// There are none.
    Nothing,
    /// Windows has no language for it.
    Unable,
    /// Another program holds the clipboard.
    Busy,
}
impl Reading {
    const ALL: [Reading; 4] = [Reading::Copied, Reading::Nothing, Reading::Unable, Reading::Busy];
    /// What is said then. `text`: what was read.
    fn says(self, text: &str) -> (&'static str, String) {
        match self {
            Reading::Copied => (tr("Text copied"), text.split_whitespace().collect::<Vec<_>>().join(" ")),
            Reading::Nothing => (tr("No text found"), tr("There are no words in this picture").into()),
            Reading::Unable => (tr("Windows cannot read text here"), tr("Add a language with text recognition in the settings of Windows").into()),
            Reading::Busy => (tr("That did not work"), tr("Another program is using the clipboard").into()),
        }
    }
}

/// The list while somebody is at it: what is there keeps its order, whatever is used, and only what is kept for good stands above
/// the rest. Something new comes first, unless it has to `wait`. Tells how many do.
fn steady(shown: &[u64], new: &[u64], kept: impl Fn(u64) -> bool, wait: bool) -> (Vec<u64>, usize) {
    let fresh = || new.iter().filter(|i| !shown.contains(i));
    let mut out: Vec<u64> = fresh().filter(|_| !wait).chain(shown.iter().filter(|i| new.contains(i))).copied().collect();
    out.sort_by_key(|i| !kept(*i));
    (out, if wait { fresh().count() } else { 0 })
}

impl App {
    /// The words in a picture were read, or not. They are said where somebody asked for them.
    pub fn words_read(&mut self, t: Option<String>, for_board: bool) {
        let text = t.as_deref().map(str::trim);
        let how = match text {
            None => Reading::Unable,
            Some("") => Reading::Nothing,
            Some(t) if self.copy(t) => Reading::Copied,
            Some(_) => Reading::Busy,
        };
        let text = text.unwrap_or_default();
        if how == Reading::Copied && self.st.cfg.feeds.clipboard {
            self.keep(StashKind::Text(text.into()));
            // It is in the list by the time somebody looks.
            self.save();
        }
        if for_board && win::tell(Role::Board, Call::WordsRead, how as usize).is_some() {
            return;
        }
        let (title, body) = how.says(text);
        self.say(title, &body);
    }
    /// The bar has read them, for the floating clipboard.
    pub fn words_there(&mut self, how: usize) {
        let how = Reading::ALL[how % Reading::ALL.len()];
        self.read_clips();
        let text = self.st.stash.items.first().filter(|_| self.st.cfg.feeds.clipboard).and_then(|i| match &i.kind {
            StashKind::Text(t) => Some(t.clone()),
            _ => None,
        });
        if how == Reading::Copied && text.is_some() {
            // They are first in the list now, or will be as soon as the pointer is gone.
            let id = self.st.stash.items.first().map(|i| i.id);
            if let Some(at) = self.st.clips.iter().position(|c| Some(*c) == id) {
                self.st.selected = at;
                self.reveal = true;
            }
        }
        let (title, body) = how.says(&text.unwrap_or_default());
        self.say(title, &body);
    }
    /// Something was copied somewhere.
    pub fn copied(&mut self, c: Copied) {
        // A code that was just offered is already there.
        if let (StashKind::Text(t), Some(code)) = (&c.kind, &self.st.code) {
            if *t == code.digits {
                return self.forget_pictures(vec![c.styled]);
            }
        }
        if !self.st.cfg.feeds.clipboard {
            return self.forget_pictures(match c.kind {
                StashKind::Image(p) => vec![p],
                _ => vec![c.styled],
            });
        }
        let shot = c.picture.is_some_and(|p| p.shot);
        // Its editor copies after every stroke. Only the last version is worth keeping.
        let front = wins::foreground();
        let editing = shot && self.st.wins.iter().any(|w| w.hwnd == front && is_shot(&w.exe, None));
        if let Some(old) = self.sketch.take().filter(|_| editing) {
            if self.st.stash.items.first().is_some_and(|i| i.id == old && !i.pinned && i.kind != c.kind) {
                let gone = self.st.stash.remove(old);
                self.forget_pictures(gone);
            }
        }
        match &c.kind {
            StashKind::Text(t) if !self.desk() => {
                let gone = self.st.stash.copy(t, &c.styled, c.looks, util::now()).1;
                self.forget_pictures(gone);
            }
            _ => self.keep_as(c.kind, c.picture),
        }
        let Some(id) = self.st.stash.items.first().map(|i| i.id) else { return };
        if editing {
            self.sketch = Some(id);
        } else if let Some(p) = c.small.filter(|_| shot) {
            self.offer(id, p);
        }
    }
    /// Something copied was too much. Programs may do that all the time, so it is not said each time.
    pub fn lost(&mut self, what: Lost) {
        if self.st.cfg.feeds.clipboard && self.too_much.tell(what, util::now()) {
            match what {
                Lost::All => self.say(tr("Too long to keep"), tr("What was copied is not in the list")),
                Lost::Looks => self.without_looks(),
            }
        }
    }
    fn without_looks(&mut self) {
        self.say(tr("Only the text was kept"), tr("It has too many styles or pictures"));
    }
    pub fn not_copied(&mut self) {
        self.say(tr("That did not work"), tr("Another program is using the clipboard"));
    }
    /// Have looks read, by a thread that starts when the first are wanted.
    pub fn look_up(&mut self, what: Looks) {
        if let Err(again) = self.to.looks.send(what) {
            self.to.looks = jobs::looks(&self.link);
            let _ = self.to.looks.send(again.0);
        }
    }
    /// Something from the list was used: it comes first now.
    fn used(&mut self, id: u64) {
        if self.desk() {
            if self.run.role == Role::Board {
                win::tell(Role::Shell, Call::UseClip, Use::Again.with(id));
            }
            return;
        }
        self.st.stash.again(id, util::now());
        self.forget_pictures(vec![]);
    }
    pub fn keep(&mut self, k: StashKind) {
        self.keep_as(k, None);
    }
    fn keep_as(&mut self, k: StashKind, p: Option<Picture>) {
        // The list belongs to the bar.
        if self.desk() {
            if let Some(i) = self.st.stash.items.iter().find(|i| self.run.role == Role::Board && i.kind == k) {
                win::tell(Role::Shell, Call::UseClip, Use::Again.with(i.id));
            }
            return;
        }
        let gone = match &k {
            // It is there without looks, and a snippet with the same letters keeps its own.
            StashKind::Text(t) => self.st.stash.copy(t, "", 0, util::now()).1,
            _ => self.st.stash.push(k, util::now(), p),
        };
        self.forget_pictures(gone);
    }
    /// The list has changed, and these pictures are no longer in it.
    pub fn forget_pictures(&mut self, gone: Vec<String>) {
        if self.desk() {
            // The bar does the same with what is on the disk.
            gone.iter().for_each(|p| self.forget_faces(p));
            return self.list_clips();
        }
        for p in gone.into_iter().filter(|p| !p.is_empty()) {
            if self.st.stash.items.iter().any(|i| i.face() == Some(&p) || i.styled == p) {
                continue;
            }
            self.forget_faces(&p);
            if own_picture(&p) {
                vault::own().remove(&pictures::label(&p));
            } else if inside(std::path::Path::new(&p), &plain_pictures()) {
                let _ = std::fs::remove_file(p);
            }
        }
        if self.st.shot.is_some_and(|s| self.st.stash.get(s.id).is_none()) {
            self.drop_shot();
        }
        if self.panel() == Some(&What::Clips) {
            self.list_clips();
        }
        self.unsaved.stash = true;
        // The floating clipboard reads what is written, and somebody may be looking at it.
        self.after(Tick::Save, if self.st.cfg.board.show { 60 } else { 500 });
        self.dirty |= topic::LISTS;
    }
    /// What was drawn of a picture so far no longer looks like it.
    fn forget_faces(&mut self, p: &str) {
        let mut icons = self.st.icons.borrow_mut();
        icons.remove(&format!("preview:{p}"));
        icons.remove(&format!("{BIG}{p}"));
        icons.remove(&format!("{}{p}", crate::icons::NOTE));
        self.st.glances.borrow_mut().remove(p);
    }
    /// A file for another program, if it is a picture that is kept here. Everything else has an address already.
    pub fn lent(&mut self, p: String, edit: bool) -> Option<String> {
        if !own_picture(&p) {
            return Some(p);
        }
        let name = self.st.stash.items.iter().find(|i| i.face() == Some(&p)).map(pictures::name)?;
        let path = self.lending.lend(vault::own(), &p, &name, edit);
        if path.is_none() {
            self.say(tr("It is no longer there"), tr("The file was moved or deleted"));
        }
        path
    }
    pub fn look_after_lent(&mut self, end: bool) {
        let changed = self.lending.look(vault::own(), end);
        self.redrawn(changed);
    }
    /// Somebody has drawn on these in another program.
    pub fn redrawn(&mut self, changed: Vec<(String, Picture)>) {
        for (id, p) in changed {
            for i in self.st.stash.items.iter_mut().filter(|i| i.face() == Some(&id)) {
                i.picture = Some(Picture { shot: i.shot(), ..p });
            }
            self.forget_faces(&id);
            if self.run.role == Role::Board {
                // The bar has a list and a preview of its own.
                for i in self.st.stash.items.iter().filter(|i| i.face() == Some(&id)) {
                    win::tell(Role::Shell, Call::UseClip, Use::Drawn.with(i.id));
                }
            }
            self.unsaved.stash = !self.desk();
            self.after(Tick::Save, 500);
            self.dirty |= topic::LISTS | topic::ICONS;
        }
    }
    pub fn save_picture(&mut self, id: u64) {
        let Some((StashKind::Image(p), name)) = self.st.stash.get(id).map(|i| (i.kind.clone(), pictures::name(i))) else { return };
        self.expect();
        self.close(false);
        let done = pictures::read(&p).and_then(|b| pictures::save_as(&util::pictures_dir()?, &name, &b));
        match done {
            Some(path) => util::thread("open", move || util::reveal(&path.to_string_lossy())),
            None => self.say(tr("That did not work"), &name),
        }
    }

    // What versions before 0.7 have left.

    /// The version before this one is not needed any more, and neither are its plain files.
    pub fn move_in(&mut self) {
        // Pictures nobody asks for any more can only be told from the others by somebody who has read the list.
        if self.unread.contains(&kept::STASH) {
            return;
        }
        let listed: Vec<String> = self.st.stash.items.iter().filter_map(|i| if let StashKind::Image(p) = &i.kind { Some(p.clone()) } else { None }).collect();
        let link = self.link.clone();
        util::thread("move in", move || {
            if let Some(moved) = pictures::move_in(vault::own(), &plain_pictures(), &listed) {
                link.send(crate::jobs::Msg::MovedIn(moved));
            }
        });
    }
    pub fn moved_in(&mut self, moved: Vec<(String, String)>) {
        for (old, id) in moved {
            for i in &mut self.st.stash.items {
                if i.kind == StashKind::Image(old.clone()) {
                    i.kind = StashKind::Image(id.clone());
                }
            }
            self.forget_faces(&old);
            self.unsaved.stash = true;
        }
        self.dirty |= topic::LISTS | topic::ICONS;
        self.save();
        if self.unsaved.any() || !self.unread.is_empty() {
            return;
        }
        let keep = self.st.stash.kept().map(pictures::label).collect::<Vec<_>>();
        let before = self.began;
        util::thread("move in", move || {
            let _ = std::fs::remove_dir_all(plain_pictures());
            vault::own().sweep(pictures::FOLDER, &keep, before);
            vault::own().retire(&kept::MISSED);
        });
    }
    /// Large pictures come in one by one while somebody goes through the list.
    pub fn thin_out(&mut self) {
        let shot = self.st.shot.and_then(|s| Some(format!("{BIG}{}", self.st.stash.get(s.id)?.face()?)));
        let open = matches!(self.panel(), Some(What::Clips | What::Board | What::Shot));
        let mut icons = self.st.icons.borrow_mut();
        let n = icons.keys().filter(|k| k.starts_with(BIG)).count();
        if !open && n > 0 || n > LARGE {
            icons.retain(|k, _| !k.starts_with(BIG) || shot.as_ref() == Some(k));
        }
    }

    // The floating clipboard, which shows the same list.

    /// Read the list again if it is another one than the last time.
    pub fn read_clips(&mut self) {
        let written = vault::own().stamps(&[kept::STASH]);
        if written == self.counted {
            return;
        }
        // It may be busy for a moment. Then the next look finds it.
        let Ok(new) = vault::own().load::<Stash>(kept::STASH) else { return };
        self.counted = written;
        let old = std::mem::replace(&mut self.st.stash, new);
        // What is gone, or was drawn on, no longer looks like it did.
        for i in &old.items {
            if let Some(p) = i.face().filter(|_| self.st.stash.get(i.id).is_none_or(|n| (n.face(), n.picture) != (i.face(), i.picture))) {
                self.forget_faces(p);
            }
        }
        self.list_clips();
    }
    /// What changes the list, or needs a file of a picture, the bar does. `true`: there is nothing left to do here.
    pub fn by_the_bar(&mut self, a: &Act) -> bool {
        let picture = |p: &str| self.st.stash.items.iter().find(|i| i.is_image() && i.face() == Some(p)).map(|i| i.id);
        let using = |p: &str, u: Use| picture(p).map(|id| (Call::UseClip, u.with(id)));
        let ask = match a {
            Act::StashPin(id) => self.st.stash.get(*id).map(|i| (Call::PinClip, *id as usize * 2 + usize::from(!i.pinned))),
            Act::StashDelete(id) => Some((Call::DropClip, *id as usize)),
            Act::StashClear => Some((Call::DropClip, 0)),
            Act::Url(p) => using(p, Use::Open),
            Act::Edit(p) => using(p, Use::Draw),
            Act::Words(p) => using(p, Use::Words),
            Act::AllWords(p) => using(p, Use::AllWords),
            Act::SavePicture(id) => Some((Call::UseClip, Use::Save.with(*id))),
            Act::Open(What::Snippet(id)) => Some((Call::UseClip, Use::Snippet.with(*id))),
            _ => None,
        };
        let Some((call, more)) = ask else { return false };
        if win::tell(Role::Shell, call, more).is_none() {
            self.say(tr("Smooth is stopped"), tr("You have the Windows taskbar"));
            return true;
        }
        if matches!(a, Act::AllWords(_)) {
            // Until the answer is there. A long picture takes its time, and if the bar ends, so does this.
            self.st.desk.notice = Some((tr("Reading the text…").into(), String::new(), Instant::now() + Duration::from_secs(300)));
            self.dirty |= topic::VIEW;
        }
        // The list here follows at once, and is the same as soon as the bar has written it down.
        call == Call::UseClip
    }
    /// The floating clipboard asks for something.
    pub fn board_asks(&mut self, c: Call, more: usize) {
        let act = match c {
            Call::PinClip => {
                let (id, on) = ((more / 2) as u64, more % 2 == 1);
                self.st.stash.get(id).is_some_and(|i| i.pinned != on).then_some(Act::StashPin(id))
            }
            Call::DropClip if more == 0 => Some(Act::StashClear),
            Call::DropClip => Some(Act::StashDelete(more as u64)),
            Call::UseClip => {
                let (how, id) = Use::of(more);
                if how == Use::Snippet {
                    return self.open(What::Snippet(id), Some(self.here()), None);
                }
                if how == Use::Again {
                    return self.used(id);
                }
                let Some(p) = self.st.stash.get(id).and_then(|i| i.face()).map(str::to_string) else { return };
                match how {
                    Use::AllWords => return crate::jobs::words(&self.link, p, true),
                    // Large, in the middle of the screen the pointer is on.
                    Use::Words => return self.open_words(p, self.here()),
                    Use::Drawn => {
                        let now = pictures::measure(&p).map(|m| (p, m));
                        return self.redrawn(now.into_iter().collect());
                    }
                    Use::Open => Some(Act::Url(p)),
                    Use::Draw => Some(Act::Edit(p)),
                    _ => Some(Act::SavePicture(id)),
                }
            }
            _ => None,
        };
        if let Some(a) = act {
            self.act(a, self.keyboard());
        }
    }
    /// The list on the disk has changed, and when the last login code came, which is never written there.
    pub fn tell_board(&self) {
        win::tell(Role::Board, Call::Clips, self.st.stash.last_code().unwrap_or(0) as usize);
    }
    /// The floating clipboard looks after the files it has lent itself, but it may have ended without that, and never come back.
    pub fn left_by_board(&mut self) {
        let theirs = pictures::Lending::new(pictures::lent_by(vault::own(), Role::Board));
        if theirs.any() && !win::there(Role::Board) {
            let left = theirs.leftovers(vault::own(), self.st.stash.items.iter().filter_map(|i| i.face()).filter(|p| own_picture(p)));
            self.redrawn(left);
        }
    }
    /// From the panel, which closes at the next click elsewhere, into the floating clipboard, which stays.
    pub fn float_clips(&mut self) {
        self.close(true);
        if win::call(Role::Board, Call::Show).is_some() {
            return;
        }
        if self.st.cfg.board.show {
            return self.start_beside(Role::Board, true);
        }
        self.set(|c| c.board.show = true);
        // Somebody is waiting for it.
        self.save();
    }
    /// Whether somebody is about to choose from it. What can be done with something is shown only then.
    pub fn choosing(&mut self) {
        let on = self.active || matches!(self.hover, Some((_, Slot::Sheet, Some(Place::Body(_)))));
        if self.st.desk.choosing.is_some_and(|was| was != on) {
            self.st.desk.choosing = Some(on);
            self.dirty |= topic::VIEW;
        }
        let at_it = self.run.role == Role::Board && (self.active || self.hover.is_some());
        if std::mem::replace(&mut self.still, at_it) && !at_it {
            self.settle_clips();
        }
    }
    /// Windows does not always tell when the pointer leaves, such as with something hanging on it that is taken to another program.
    pub fn look_for_pointer(&mut self) {
        let Some(s) = self.screens.first().filter(|_| self.hover.is_some() && !self.run.hands_off && matches!(self.grab, Grab::None)) else { return };
        let at = util::cursor();
        let (x, y) = s.desktop_point(at.0, at.1);
        if s.hit(&self.st, x, y).is_none() {
            self.point(0, None);
            self.choosing();
        }
    }
    /// Nobody is at it any more, so everything may go where it belongs.
    pub fn settle_clips(&mut self) {
        self.still = false;
        if std::mem::take(&mut self.found) {
            // It was found, so the whole list can come back.
            self.st.drafts.insert(Field::Clips, TextBox::default());
            return self.first_clip();
        }
        self.list_clips();
    }
    /// The window that is to have what is chosen.
    fn target(&self) -> isize {
        let front = wins::foreground();
        // The floating clipboard leaves the keyboard where it is, unless somebody writes in it.
        if self.run.role == Role::Board && front != 0 && !self.screens.iter().any(|s| s.input == front) {
            return front;
        }
        self.before()
    }
    /// The keyboard goes back to whoever had it before the floating clipboard took it.
    pub fn give_back(&self) {
        let (front, to) = (wins::foreground(), self.before());
        if !self.run.hands_off && self.screens.iter().any(|s| s.input == front) && to != 0 && wins::exists(to) {
            wins::activate(to);
        }
    }

    // The list.

    /// Look up what the list shows, and stay with what was selected.
    pub fn list_clips(&mut self) {
        let st = &mut self.st;
        let on = st.clips.get(st.selected).copied();
        let new = st.stash.find(st.draft(Field::Clips), st.sort);
        (st.clips, st.desk.fresh) = if self.still && !st.clips.is_empty() {
            let kept = |id| st.stash.get(id).is_some_and(|i| i.pinned);
            steady(&st.clips, &new, kept, self.hover.is_some())
        } else {
            (new, 0)
        };
        let at = on.and_then(|o| st.clips.iter().position(|c| *c == o));
        st.selected = at.unwrap_or(st.selected.min(st.clips.len().saturating_sub(1)));
        self.dirty |= topic::LISTS;
    }
    pub fn open_clips(&mut self) {
        self.st.drafts.insert(Field::Clips, TextBox::default());
        self.st.now = util::local_now();
        self.sort_clips(Sort::All);
        if self.run.role != Role::Board {
            self.set_field(Some(Field::Clips));
        }
    }
    pub fn sort_clips(&mut self, s: Sort) {
        self.st.sort = s;
        self.first_clip();
    }
    /// Another list: begin at its top.
    pub fn first_clip(&mut self) {
        self.found = false;
        self.st.clips.clear();
        self.list_clips();
        self.st.selected = self.st.newest();
        self.reveal = true;
        self.dirty |= topic::VIEW;
    }
    /// The pointer has moved: what it is on is selected.
    pub fn point_clip(&mut self) {
        self.choosing();
        if !self.lists_clips() || self.shown.menu.is_some() {
            return;
        }
        let Some((h, slot, Some(place @ Place::Body(_)))) = self.hover else { return };
        let Some(Act::Paste(id)) = self.screens.iter().find(|s| s.input == h).and_then(|s| s.spot(slot, place)).map(|(s, _)| s.act.clone()) else { return };
        if let Some(i) = self.st.clips.iter().position(|c| *c == id).filter(|i| *i != self.st.selected) {
            self.st.selected = i;
            self.dirty |= topic::VIEW;
        }
    }
    /// Whether the list is open, in either of its places.
    fn lists_clips(&self) -> bool {
        matches!(self.panel(), Some(What::Clips | What::Board))
    }
    /// The keyboard in the list; `false` when the key means nothing there.
    pub fn clips_key(&mut self, k: VIRTUAL_KEY, ctrl: bool) -> bool {
        if !self.lists_clips() || self.focus.is_some() || self.shown.menu.is_some() {
            return false;
        }
        let (n, at) = (self.st.clips.len(), self.st.selected);
        let grid = self.st.sort == Sort::Pictures;
        let row = if grid { clips::columns(&self.st) } else { 1 };
        let last = n.saturating_sub(1);
        let on = self.st.clips.get(at).copied();
        let to = match k {
            VK_UP if at >= row => at - row,
            // The last row may be a short one.
            VK_DOWN if at / row < last / row => (at + row).min(last),
            VK_UP | VK_DOWN => at,
            VK_LEFT | VK_RIGHT if grid && (k == VK_LEFT) != smooth_core::i18n::backwards() => at.saturating_sub(1),
            VK_LEFT | VK_RIGHT if grid => (at + 1).min(last),
            VK_PRIOR => at.saturating_sub(row * clips::PAGE),
            VK_NEXT => (at + row * clips::PAGE).min(last),
            VK_HOME if ctrl => 0,
            VK_END if ctrl => last,
            VK_TAB if ctrl => {
                let i = Sort::ALL.iter().position(|s| *s == self.st.sort).unwrap_or(0);
                self.sort_clips(Sort::ALL[(i + 1) % Sort::ALL.len()]);
                return true;
            }
            _ => {
                let Some(id) = on else { return false };
                let text = self.st.drafts.get(&Field::Clips);
                let act = match k {
                    VK_RETURN if ctrl => Act::StashCopy(id),
                    VK_RETURN => Act::Paste(id),
                    VK_P if ctrl => Act::StashPin(id),
                    // These belong to the text of the search as long as they can do something there.
                    VK_C if ctrl && text.is_none_or(|t| t.selected().is_empty()) => Act::StashCopy(id),
                    VK_DELETE if text.is_none_or(|t| t.selected().is_empty() && t.caret == t.len()) => Act::StashDelete(id),
                    _ => return false,
                };
                self.act(act, self.keyboard());
                return true;
            }
        };
        self.st.selected = to;
        self.reveal = true;
        self.dirty |= topic::VIEW;
        true
    }

    pub fn open_snippet(&mut self, id: u64) {
        let styled = self.st.stash.get(id).map(|i| i.styled.clone()).filter(|s| own_picture(s));
        self.save_soon = false;
        self.st.begin_snippet(id, None);
        if let Some(s) = styled {
            self.st.await_sheet(id);
            self.look_up(Looks::Open(id, s));
        }
        let named = !self.st.draft(Field::SnippetName).is_empty();
        self.set_field(Some(if named { Field::Snippet } else { Field::SnippetName }));
    }
    pub fn save_snippet(&mut self) {
        let Some(What::Snippet(id)) = self.panel().cloned() else { return };
        self.save_soon = self.st.sheet_waits();
        if self.save_soon {
            return;
        }
        // Who takes no looks gets the letters, and none of the pictures between them.
        let rich = self.st.sheet.rich.clone();
        let text = rich.as_ref().map_or_else(|| self.st.draft(Field::Snippet).to_string(), |r| r.letters());
        let text = text.replace('\n', "\r\n");
        if text.trim().is_empty() {
            return self.set_field(Some(Field::Snippet));
        }
        let mut name: String = self.st.draft(Field::SnippetName).split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            // Better than none: how it begins.
            name = text.split_whitespace().take(4).collect::<Vec<_>>().join(" ").chars().take(40).collect();
        }
        let styled = match &rich {
            Some(r) => match sheet::keep(vault::own(), r) {
                Some(s) => s,
                // It stays open, so nothing is lost.
                None => return self.say(tr("That did not work"), &name),
            },
            None => Default::default(),
        };
        let at = self.st.stash.write(id, &name, &text, util::now());
        let gone = self.st.stash.dress(at, &styled.0, styled.1);
        self.st.end_snippet(id);
        self.close(true);
        self.forget_pictures(gone);
        self.say(tr("Snippet saved"), &name);
    }

    /// The looks of the snippet that was opened.
    pub fn sheet_came(&mut self, id: u64, styled: &str, new: Option<Ready>) {
        if self.st.sheet_came(id, styled, new) {
            self.sheet_settled(true);
        }
        self.save_now();
    }
    /// The looks of what was pasted into it.
    pub fn looks_laid(&mut self, n: u64, new: Result<Ready, Not>) {
        // Somebody may have changed it by hand. Otherwise it is too much, or there is no room for it.
        let much = self.st.lays(n) && !matches!(new, Err(Not::Blank));
        if self.st.lay_looks(n, new.ok()) {
            self.sheet_settled(false);
        } else if much {
            self.without_looks();
        }
        self.save_now();
    }
    fn save_now(&mut self) {
        if self.save_soon && !self.st.sheet_waits() {
            self.save_snippet();
        }
    }

    /// The chosen letters are to look like that, or the next ones. `None`: like nothing in particular.
    pub fn dress(&mut self, c: Option<Change>) {
        // For a moment after it was opened it is not there yet.
        if !matches!(self.panel(), Some(What::Snippet(_))) || self.st.sheet.waits.is_some() {
            return;
        }
        match c {
            Some(c) => self.st.dress_snippet(c),
            None => self.st.undress_snippet(),
        }
        self.set_field(Some(Field::Snippet));
        self.edited(Field::Snippet);
        self.dirty |= topic::EDIT | topic::VIEW;
    }
    /// Copying and pasting inside the snippet keeps the looks. `false`: it is an ordinary key after all.
    pub fn styled_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let host = self.link_host();
        let t = self.st.drafts.entry(Field::Snippet).or_default();
        let (a, b) = t.selection();
        match k {
            VK_C | VK_X | VK_INSERT if ctrl && a != b => {
                let Some(rich) = &self.st.sheet.rich else { return false };
                let part = rich.part(a, b);
                if !clipboard::write(host, &clipboard::Clip::Styled(part.letters().replace('\n', "\r\n"), part.html())) {
                    self.not_copied();
                } else if k == VK_X {
                    t.insert("");
                }
                true
            }
            // With Shift only the letters are wanted.
            VK_V if ctrl && !shift => {
                let Some(clipboard::Clip::Styled(text, html)) = clipboard::read(host) else { return false };
                // The letters at once, and what they look like when it has been read.
                match self.st.lay_letters(&text) {
                    Some(_) if html.is_empty() => self.without_looks(),
                    Some(n) => self.look_up(Looks::Lay(n, html, clipboard::owner_program().unwrap_or_default())),
                    None => {}
                }
                self.reveal = true;
                true
            }
            _ => false,
        }
    }

    // Using it.

    /// Put it on the clipboard, if it is still there.
    fn put(&mut self, k: &StashKind, html: Option<String>) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        let clip = match k {
            StashKind::Code { code, .. } => {
                let ok = clipboard::write_secret(self.link_host(), code);
                if !ok {
                    self.not_copied();
                }
                return ok;
            }
            StashKind::Text(t) => Some(match html {
                Some(h) => clipboard::Clip::Styled(t.clone(), h),
                None => clipboard::Clip::Text(t.clone()),
            }),
            StashKind::Files(f) => Some(f.iter().filter(|f| std::path::Path::new(f).exists()).cloned().collect::<Vec<_>>()).filter(|f| !f.is_empty()).map(clipboard::Clip::Files),
            StashKind::Image(p) => pictures::read(p).map(clipboard::Clip::Png),
        };
        match clip {
            Some(c) => {
                let ok = clipboard::write(self.link_host(), &c);
                if !ok {
                    self.not_copied();
                }
                ok
            }
            None => {
                self.say(tr("It is no longer there"), tr("The file was moved or deleted"));
                false
            }
        }
    }
    pub fn copy_item(&mut self, id: u64) {
        let Some((k, styled)) = self.st.stash.get(id).map(|i| (i.kind.clone(), i.styled.clone())) else { return };
        self.copy_kind(Some(id), k, styled);
    }
    /// `id`: its number, if it is in the list already.
    fn copy_kind(&mut self, id: Option<u64>, k: StashKind, styled: String) {
        self.set_out(k, styled, Out::Copy(id, self.panel().cloned()));
    }
    fn move_up(&mut self, id: Option<u64>, k: &StashKind) {
        match id {
            Some(id) => self.used(id),
            None => self.keep(k.clone()),
        }
    }
    fn set_out(&mut self, k: StashKind, styled: String, to: Out) {
        let looks = (!styled.is_empty()).then(|| jobs::html(styled));
        self.pasting = Some(Pasting { what: Some(k), looks, to, since: Instant::now(), there: None });
        self.go_on_pasting();
    }
    /// Copy it, go back to the window the user was in, and press Ctrl+V there.
    pub fn paste(&mut self, id: u64) {
        let Some((k, styled)) = self.st.stash.get(id).map(|i| (i.kind.clone(), i.styled.clone())) else { return };
        self.paste_kind(Some(id), k, styled);
    }
    /// The same with the text written differently, which is a new text in the list.
    pub fn paste_as(&mut self, id: u64, how: How) {
        let Some(t) = self.st.stash.get(id).and_then(|i| how.from(&i.kind)) else { return };
        self.paste_kind(None, StashKind::Text(t), String::new());
    }
    fn paste_kind(&mut self, id: Option<u64>, k: StashKind, styled: String) {
        let to = self.target();
        // Windows does not pass keys on to a program that may do more than we may.
        let blocked = to == 0 || !wins::exists(to) || wins::is_shell(wins::pid(util::hwnd(to))) || wins::elevated(wins::pid(util::hwnd(to))) && !wins::elevated(std::process::id());
        if blocked || self.run.hands_off {
            return self.copy_kind(id, k, styled);
        }
        // Moving up is for when nobody is looking any more. The floating one stays, and keeps its order as long as somebody is at it.
        self.close(false);
        self.move_up(id, &k);
        if self.run.role == Role::Board && !self.st.draft(Field::Clips).is_empty() {
            self.found = true;
            if !self.still {
                self.settle_clips();
            }
        }
        self.set_out(k, styled, Out::Paste(to));
    }
    /// The next step on the way. It waits for the keys that chose it to be released: an Enter that is
    /// still down would repeat in the other window, and in a chat that sends the message.
    pub fn go_on_pasting(&mut self) {
        let Some(mut p) = self.pasting.take() else { return };
        if let Some(k) = p.what.take() {
            let waited = p.since.elapsed();
            // What somebody has just copied elsewhere would be gone.
            let unread = self.st.cfg.feeds.clipboard && !self.desk() && waited < FIRST && clipboard::sequence() != jobs::SEEN.load(SeqCst);
            let Some(html) = (if unread { None } else { looks_there(&p.looks, waited) }) else {
                p.what = Some(k);
                self.pasting = Some(p);
                return self.later(Tick::Paste, 12);
            };
            if !self.put(&k, html) {
                return;
            }
            p.since = Instant::now();
            match &p.to {
                Out::Paste(to) => wins::activate(*to),
                Out::Copy(id, open) => {
                    self.move_up(*id, &k);
                    // Somebody may have opened something else while it was read.
                    if self.panel() == open.as_ref() {
                        self.close(true);
                    }
                    self.say(tr("Copied"), "");
                }
            }
        }
        let Out::Paste(to) = p.to else { return };
        if p.since.elapsed() > Duration::from_secs(3) || !wins::exists(to) {
            return self.say(tr("Copied"), tr("Ctrl+V puts it where you want it"));
        }
        if wins::foreground() != to {
            p.there = None;
        } else if !keys::busy() {
            // The window needs a moment to give the keyboard to the field that had it.
            if p.there.get_or_insert_with(Instant::now).elapsed() >= Duration::from_millis(30) {
                return keys::paste();
            }
        }
        self.pasting = Some(p);
        self.after(Tick::Paste, 12);
    }

    // A screenshot on offer.

    fn offer(&mut self, id: u64, p: Pixels) {
        if !self.st.cfg.alerts.shots || self.game {
            return;
        }
        let Some(path) = self.st.stash.get(id).and_then(|i| i.face()).map(str::to_string) else { return };
        let now = Instant::now();
        if !self.shots.accept(id, now) {
            return;
        }
        self.stop_flight();
        let b = Bitmap::new(p.w, p.h, p.bgra);
        self.st.icons.borrow_mut().insert(format!("{BIG}{path}"), Some(b.clone()));
        if self.st.toast.as_ref().is_some_and(|t| t.note.aumid.starts_with(SNIPPING)) {
            self.st.toast = None;
        }
        // The old one makes room.
        if self.panel() == Some(&What::Shot) {
            self.close(false);
        }
        let away = !self.motion.flight().is_zero();
        let until = now + Duration::from_secs(self.st.cfg.alerts.seconds as u64) + self.motion.flight();
        self.st.shot = Some(Shot { id, until, away });
        self.flight = away.then(|| Flight { picture: b, at: self.pointer(), width: 230.0, fresh: true });
        self.dirty |= topic::PILL | topic::NOTES;
    }
    /// The pill knows where the picture goes, so off it flies.
    pub fn take_off(&mut self) {
        let Some(f) = self.flight.take() else { return };
        let m = util::monitor_at(f.at.0, f.at.1);
        let (st, motion) = (&self.st, self.motion);
        let time = self.screens.iter_mut().find(|s| s.m.id == m).and_then(|s| s.fly(st, motion, &f));
        // Switch from the moving picture to the thumbnail in the same compositor update.
        self.at(Tick::Land, Instant::now() + time.unwrap_or_default());
    }
    pub fn land(&mut self) {
        let Some(s) = self.st.shot.as_mut().filter(|s| s.away) else { return };
        s.away = false;
        self.dirty |= topic::PILL;
        for screen in &mut self.screens {
            if screen.end_flight() {
                screen.land(Island::Pill, self.motion);
            }
        }
    }

    fn stop_flight(&mut self) {
        self.cancel(Tick::Land);
        self.flight = None;
        for screen in &mut self.screens {
            screen.end_flight();
        }
    }

    /// Its time is up, unless somebody is busy with it.
    pub fn shot_expires(&mut self) {
        let now = Instant::now();
        let Some(s) = self.st.shot.filter(|s| s.until <= now) else { return };
        let looking = self.panel() == Some(&What::Shot) || self.taking.is_some() || matches!(self.hover, Some((_, Slot::Bar(Island::Pill), _)));
        if looking {
            self.st.shot = Some(Shot { until: now + LINGER, ..s });
        } else {
            self.drop_shot();
        }
    }
    pub fn drop_shot(&mut self) {
        if self.st.shot.take().is_some() {
            self.stop_flight();
            if self.panel() == Some(&What::Shot) {
                self.close(false);
            }
            self.dirty |= topic::PILL | topic::NOTES;
            self.thin_out();
        }
    }
    /// Is this the Snipping Tool telling what the pill already shows?
    pub fn told_by_shot(&self, aumid: &str) -> bool {
        aumid.starts_with(SNIPPING) && self.shots.recent(Instant::now())
    }
    pub fn draw_on(&mut self, path: String) {
        let Some(path) = self.lent(path, true) else { return };
        self.expect();
        self.close(false);
        self.drop_shot();
        util::thread("edit", move || {
            apps::draw_on(&path);
        });
    }

    // Dragging it into another program.

    pub fn take_out(&mut self, id: u64, scale: f32) {
        let Some(item) = self.st.stash.get(id).cloned() else { return };
        let load = match &item.kind {
            StashKind::Text(t) => Load::Text(t.clone(), item.styled.clone()),
            StashKind::Code { code: t, .. } => Load::Text(t.clone(), String::new()),
            StashKind::Files(f) => Load::Files(f.clone()),
            StashKind::Image(p) => match self.lent(p.clone(), false) {
                Some(p) => Load::Files(vec![p]),
                None => return,
            },
        };
        // What hangs on the pointer: the picture, or a scrap with the text or the name on it.
        let face = item.face().and_then(|p| [BIG, "preview:"].iter().find_map(|k| self.st.icons.borrow().get(&format!("{k}{p}")).cloned().flatten()));
        let (w, h) = match &face {
            Some(b) => {
                let k = (200.0 / b.w as f32).min(150.0 / b.h as f32).min(1.0);
                ((b.w as f32 * k).max(24.0), (b.h as f32 * k).max(24.0))
            }
            None => ((self.gfx.shared.measure(&clips::title(&item), 13.0, 400, None).0 + 62.0).clamp(90.0, 280.0), 44.0),
        };
        let (pw, ph) = ((w * scale).ceil() as u32, (h * scale).ceil() as u32);
        let (st, monitor) = (&self.st, self.st.monitor);
        let drawn = self.gfx.offscreen(pw, ph, scale, |p| {
            let a = p.area();
            match &face {
                Some(b) => {
                    p.image(b, a, 12.0, 1.0);
                    p.stroke(a, 12.0, 1.0, st.pal.line);
                }
                None => {
                    let mut ui = Ui::new(p, st, crate::ui::Ctx { apps: 0, monitor, w, h });
                    let c = ui.c;
                    ui.p.fill(a, 13.0, if c.dark { smooth_core::color::rgb(0x26262b) } else { smooth_core::color::rgb(0xf6f6f8) });
                    let mut r = a.inset(7.0, 7.0);
                    clips::tile(&ui, &item, r.cut_left(30.0), 9.0);
                    r.cut_left(9.0);
                    ui.text(&clips::title(&item), rect(r.x, r.y, r.w, r.h), 13.0, 400, c.text);
                    ui.out = Default::default();
                }
            }
        });
        let Ok(bgra) = drawn else { return };
        win::capture(None);
        // Back to the program the user came from, which is often where it goes.
        self.close(true);
        // It is on the pointer now, and no longer in the pill.
        if let Some(s) = self.st.shot.as_mut().filter(|s| s.id == id) {
            s.away = true;
            self.stop_flight();
            self.dirty |= topic::PILL;
        }
        self.taking = Some(Taking { id, look: Bitmap::new(pw, ph, bgra), size: (w, h), face, at: self.pointer(), when: Instant::now(), speed: 0.0, lean: 0.0 });
        self.aside();
        self.hang();
        if self.run.hands_off || !take::start(&self.link, load) {
            self.taken(false);
        }
    }
    /// The pointer goes somewhere with it.
    pub fn drag_on(&mut self) {
        let (at, calm) = (self.pointer(), self.motion.flight().is_zero());
        let Some(t) = self.taking.as_mut().filter(|t| t.at != at) else { return };
        let secs = t.when.elapsed().as_secs_f32().max(0.001);
        // Smoothed over some 50 ms, because single steps of a mouse say little.
        t.speed += ((at.0 - t.at.0) as f32 / secs - t.speed) * (secs / 0.05).min(1.0);
        let lean = if calm { 0.0 } else { (t.speed * -0.006).clamp(-10.0, 10.0) };
        // Small differences are not worth a new start of the spring.
        if (lean - t.lean).abs() > 1.0 {
            t.lean = lean;
        }
        let other = util::monitor_at(at.0, at.1) != util::monitor_at(t.at.0, t.at.1);
        (t.at, t.when) = (at, Instant::now());
        self.later(Tick::Level, 70);
        if other {
            self.aside();
        }
        self.hang();
    }
    /// The pointer has stopped.
    pub fn level(&mut self) {
        if let Some(t) = &mut self.taking {
            (t.speed, t.lean) = (0.0, 0.0);
            self.hang();
        }
    }
    fn hang(&mut self) {
        let Some(t) = &self.taking else { return };
        for s in &mut self.screens {
            let _ = s.hold(self.motion, &t.look, t.size, t.at, t.lean);
        }
    }
    /// It was let go of, over a program that took it or not.
    pub fn taken(&mut self, yes: bool) {
        let Some(t) = self.taking.take() else { return };
        self.cancel(Tick::Level);
        let shot = self.st.shot.filter(|s| s.id == t.id);
        // A screenshot nobody wanted returns to the pill.
        let back = t.face.filter(|_| shot.is_some() && !yes && !self.motion.flight().is_zero());
        for s in &mut self.screens {
            s.let_go(self.motion, back.is_none());
        }
        if let Some(s) = shot {
            if yes {
                self.drop_shot();
            } else {
                self.st.shot = Some(Shot { until: Instant::now() + AGAIN, away: back.is_some(), ..s });
                self.flight = back.map(|picture| Flight { picture, at: self.pointer(), width: t.size.0, fresh: false });
                self.dirty |= topic::PILL | topic::NOTES;
            }
        }
        self.aside();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_text_waits_for_its_own_looks_and_for_no_others() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (first, rx) = (Duration::ZERO, Some(rx));
        assert_eq!(looks_there(&None, first), Some(None), "it has none");
        assert_eq!(looks_there(&rx, first), None);
        assert_eq!(looks_there(&rx, PATIENCE), Some(None), "then without them");
        tx.send(Some("<b>x</b>".to_string())).unwrap();
        assert_eq!(looks_there(&rx, first), Some(Some("<b>x</b>".into())));
        drop(tx);
        assert_eq!(looks_there(&rx, first), Some(None), "whoever read them is gone");
    }
    #[test]
    fn only_what_is_in_the_folder_is_ours() {
        let dir = std::path::Path::new(r"C:\Data\stash");
        let is = |p: &str| inside(std::path::Path::new(p), dir);
        assert!(is(r"C:\Data\stash\1.png"));
        for p in [r"C:\Data\stash\..\..\Users\me\thesis.docx", r"C:\Data\stash/../x", r"C:\Data\stash2\1.png", r"..\stash\1.png", ""] {
            assert!(!is(p), "{p}");
        }
    }
    #[test]
    fn nothing_moves_from_under_the_pointer() {
        let kept = |id| id == 9;
        // The third was used, and is first in the list of the bar.
        assert_eq!(steady(&[9, 1, 2, 3], &[9, 3, 1, 2], kept, false), (vec![9, 1, 2, 3], 0));
        // Something new waits as long as the pointer is there, and then comes first.
        assert_eq!(steady(&[9, 1, 2, 3], &[9, 4, 3, 1, 2], kept, true), (vec![9, 1, 2, 3], 1));
        assert_eq!(steady(&[9, 1, 2, 3], &[9, 4, 3, 1, 2], kept, false), (vec![9, 4, 1, 2, 3], 0));
        // What is deleted goes at once, and what is kept goes to the others that are.
        assert_eq!(steady(&[9, 1, 2, 3], &[9, 3, 1], kept, true), (vec![9, 1, 3], 0));
        assert_eq!(steady(&[1, 2, 9], &[9, 1, 2], kept, true), (vec![9, 1, 2], 0));
    }
    #[test]
    fn a_picture_and_its_use_travel_as_one_number() {
        Reading::ALL.into_iter().enumerate().for_each(|(n, r)| assert_eq!(r as usize, n));
        for u in Use::ALL {
            for id in [1, 7, 1 << 40] {
                assert_eq!(Use::of(u.with(id)), (u, id));
            }
        }
    }
}
