//! Everything the interface can show, and everything it can ask for.
use crate::kept::Kind;
use crate::sheet::{Ready, Sheet};
use crate::startup::Do;
use smooth_compose::Bitmap;
use smooth_core::agents::{Agent, Phase};
use smooth_core::clean::How;
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Agents, AppsOn, Config, Island};
use smooth_core::date::Date;
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Town, Weather};
use smooth_core::ics::Event;
use smooth_core::meet;
use smooth_core::release::{Release, Version};
use smooth_core::rich::Rich;
use smooth_core::stash::{Sort, Stash};
use smooth_core::store::{OwnEvent, ScreenTime, Todo};
use smooth_core::tasks::Task;
use smooth_core::undo::{same_order, Undo};
use smooth_core::usage::Plan;
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How many events of a day have room at a time.
pub const EVENTS: usize = 4;

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Island(Island),
    Home,
    Start,
    Code,
    /// What was copied, to choose from.
    Clips,
    /// The screenshot that was just taken.
    Shot,
    /// A picture, to choose from the words in it.
    Words,
    /// Writing a text that is kept under a name: which one, or 0 for a new one.
    Snippet(u64),
    /// A new version, and what is new in it.
    Update,
    Switcher,
    Quick(Quick),
    Widget(Island),
    Weather,
    /// The windows of one app.
    Windows(String),
    /// One of them, taken from there by the pointer.
    Carried(isize),
    /// Small pictures of the screen to drop it on, and the part that is meant.
    Snap(Option<(u8, u8)>),
    /// The apps in a folder of the bar.
    Folder(String),
    Menu(Menu),
    Tip(String),
    Settings(Page),
    /// Putting the bar together. The islands can be dragged as long as this is open.
    Customize,
    /// The same after an island was held: only a line next to the bar.
    Arrange,
    Welcome(u8),
    /// All of the window to manage Smooth from.
    Manager(Pane),
    /// The small widget.
    Gadget,
    /// The floating clock.
    Clock,
    /// The floating clipboard.
    Board,
    /// The sticky notes.
    Stickies,
    /// The floating battery.
    Battery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    Tray,
    Wifi,
    Bluetooth,
    Sound,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    App(String),
    /// A folder on the bar.
    Folder(String),
    Desktops,
    Profiles,
    Layouts,
    /// The app a profile comes with.
    ProfileApp(u32),
    /// For what floats: the small widget, the clock, or the clipboard.
    Floating(crate::win::Role),
    StartApp(String),
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    /// So does this.
    Sure(Deed),
    File(String),
    Bar,
    Power,
    /// The languages to choose from.
    Language,
    /// What can be chosen for a call or an alarm, such as how long it sleeps. By its key.
    Call(String),
    Stash(u64),
    /// The ways to write a copied text before it is pasted.
    Clean(u64),
    /// Typefaces for the snippet that is being written.
    Letters,
    /// The app that opens beside this one.
    Partner(String),
    /// A button of one's own.
    Button(u32),
    /// A program in one of the lists of those that need the most. By its file.
    Program(String),
    /// A program that may have nothing but its icon in the notification area.
    Tray(Option<u32>, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Look,
    Bar,
    Apps,
    /// What starts with Windows.
    Startup,
    /// What Windows does for its maker.
    Debloat,
    Spaces,
    Home,
    /// Everything that floats.
    Floating,
    /// How the clock among them looks, which `Floating` leads to.
    Clock,
    Search,
    Alerts,
    Keys,
    Ai,
    Feeds,
    Privacy,
    About,
}
impl Page {
    pub const ALL: [Page; 17] = [
        Page::General,
        Page::Look,
        Page::Bar,
        Page::Apps,
        Page::Startup,
        Page::Debloat,
        Page::Spaces,
        Page::Home,
        Page::Floating,
        Page::Clock,
        Page::Search,
        Page::Alerts,
        Page::Keys,
        Page::Ai,
        Page::Feeds,
        Page::Privacy,
        Page::About,
    ];
}
impl Page {
    /// The one it is reached from, or itself.
    pub fn from(self) -> Page {
        if self == Page::Clock {
            Page::Floating
        } else {
            self
        }
    }
}

/// The pages of the manager: looking after Smooth, and the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pane {
    #[default]
    Overview,
    Backup,
    Updates,
    Fix,
    Set(Page),
}
impl Pane {
    /// From the top. What `About` tells is under `Updates` here.
    pub fn all() -> impl Iterator<Item = Pane> {
        [Pane::Overview, Pane::Backup, Pane::Updates, Pane::Fix].into_iter().chain(Page::ALL.into_iter().filter(|p| *p != Page::About).map(Pane::Set))
    }
    /// Those in the list of pages.
    pub fn listed() -> impl Iterator<Item = Pane> {
        Pane::all().filter(|p| p.from() == *p)
    }
    pub fn from(self) -> Pane {
        if let Pane::Set(p) = self {
            Pane::Set(p.from())
        } else {
            self
        }
    }
    /// How it is named between programs.
    pub fn number(self) -> usize {
        Pane::all().position(|p| p == self).unwrap_or(0)
    }
    pub fn of(n: usize) -> Pane {
        Pane::all().nth(n).unwrap_or_default()
    }
    /// Where a page of the settings is.
    pub fn page(p: Page) -> Pane {
        if p == Page::About {
            Pane::Updates
        } else {
            Pane::Set(p)
        }
    }
}

/// What the manager and the small widget know about Smooth, which runs next to them or not.
#[derive(Clone, Debug, Default)]
pub struct Desk {
    pub running: bool,
    /// It runs beside the taskbar.
    pub trial: bool,
    /// Since when, in local time.
    pub since: Option<i64>,
    pub things: crate::deeds::Things,
    /// The version somebody can go back to.
    pub before: Option<Version>,
    /// The small widget is there.
    pub widget: bool,
    pub no_picture: bool,
    /// How wide the main screen is, in units of the interface.
    pub width: f32,
    /// Something to say, and until when.
    pub notice: Option<(String, String, Instant)>,
    /// Something is being done that takes a moment.
    pub busy: Option<Deed>,
    // The small widget: folded or not, how tall its list is, its upper right corner on the screen, and whether it is being dragged.
    pub folded: bool,
    pub tall: f32,
    /// How tall what is said is there.
    pub notice_tall: f32,
    pub corner: (f32, f32),
    pub held: bool,
    /// How much larger the widget was pulled than it comes, and how tall its list is since then.
    pub zoom: Option<f32>,
    pub list: Option<f32>,
    /// How wide and how tall the floating clipboard was pulled.
    pub board: Option<(f32, f32)>,
    /// What the sticky notes show.
    pub notes: NoteView,
    /// This window has only that one.
    pub slip: Option<u32>,
    /// How large the floating clock is while it is being pulled.
    pub size: Option<f32>,
    /// For the floating clipboard: whether somebody is choosing from it, with the pointer or the keys. `None` where that is always so.
    pub choosing: Option<bool>,
    /// For the floating clipboard: how many new things wait until the pointer is gone, so that they push nothing away from under it.
    pub fresh: usize,
    /// For the floating clipboard: when the last login code came. The bar has it, and it is never written down.
    pub code: Option<i64>,
    /// For what comes with the bar: whether there has been one, and since when there is none any more.
    pub gone: Option<Option<Instant>>,
    /// For the floating battery: since when there is none.
    pub flat: Option<Instant>,
}
impl Desk {
    pub fn zoom(&self) -> f32 {
        self.zoom.unwrap_or(1.0)
    }
}

/// The pages of the sticky notes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoteTab {
    #[default]
    Now,
    /// For a day that has not come yet.
    Planned,
    History,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteTool {
    Look,
    Day,
    Alarm,
    /// Everything else that can be done with it.
    More,
}
/// How the alarm of a note is changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ring {
    Day(Date),
    /// Minutes later, or earlier.
    By(i64),
    Off,
}
#[derive(Clone, Debug, Default)]
pub struct NoteView {
    pub tab: NoteTab,
    pub which: smooth_core::stickies::Which,
    /// How often older ones were asked for.
    pub pages: usize,
    pub tool: Option<(u32, NoteTool)>,
    /// The month its calendar shows.
    pub month: Option<Date>,
    /// Only those with this tag.
    pub tag: Option<String>,
    /// All of them are shown, and not only one row.
    pub tags: bool,
    /// What is locked can be read: Windows knows who is there.
    pub open: bool,
    /// One is being dragged, or something from another program, and lies over that one.
    pub over: Option<u32>,
}
impl NoteView {
    pub fn most(&self) -> usize {
        crate::views::stickies::SOME * (self.pages + 1)
    }
    /// The first day of it.
    pub fn month(&self, today: Date) -> Date {
        let d = self.month.unwrap_or(today);
        Date::new(d.y, d.m, 1)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stash,
    Todo,
    Notes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Search,
    Todo,
    Agenda,
    Timer,
    WifiPassword,
    Town,
    Github,
    Calendar,
    /// A file or address with limits.
    Limits,
    Name,
    Font,
    /// The typeface of the floating clock, and colours of one's own for it and for what is behind it.
    ClockFont,
    ClockColor,
    ClockBack,
    /// A program that is to be treated as a game.
    Game,
    /// The search of the small widget.
    Find,
    Filter,
    /// The search in what was copied.
    Clips,
    /// The name and the text of a snippet.
    SnippetName,
    Snippet,
    /// The name of the folder that is open.
    Folder,
    /// The name of a profile of the bar, and when it is used.
    Profile(u32),
    Hours(u32),
    /// The name of a window layout.
    Layout(u32),
    /// What a button of one's own is called, and what it opens.
    ButtonName(u32),
    /// A city for the floating clock, and a day to count down to.
    City,
    Ahead,
    ButtonDoes(u32),
    /// What is on a sticky note, when it rings, and what is looked for in all of them.
    Sticky(u32),
    StickyTime(u32),
    StickyFind,
}

impl Field {
    /// It has room for more than one line.
    pub fn lines(self) -> bool {
        matches!(self, Field::Snippet | Field::Sticky(_))
    }
    /// What is written in it, to go on at its end.
    pub fn with(self, text: &str) -> TextBox {
        if self.lines() {
            TextBox::many(text)
        } else {
            TextBox::new(text)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    App(String),
    Seek,
    Tint,
    IconSize,
    /// Between the islands.
    Gap,
    ClockSize,
    ClockOpacity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// A change to the settings.
#[derive(Clone)]
pub struct Change(pub Rc<dyn Fn(&mut Config)>);
impl Change {
    pub fn new(f: impl Fn(&mut Config) + 'static) -> Change {
        Change(Rc::new(f))
    }
}
impl std::fmt::Debug for Change {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_tuple("Change").finish()
    }
}
/// Nobody can look into them. `Act::same` tells them apart by their names.
impl PartialEq for Change {
    fn eq(&self, _: &Change) -> bool {
        true
    }
}

/// Something done to Smooth as a whole, by the window to manage it from or by the small widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    Start,
    /// Beside the taskbar, without replacing anything.
    Trial,
    Stop,
    Restart,
    TaskbarBack,
    /// A copy of the settings, there and back.
    Backup,
    Restore,
    Reset,
    Clear(Kind),
    /// To the version before.
    GoBack,
    CopyReport,
    /// Have the small widget, or do without it.
    Widget(bool),
    /// Put everything that floats back to where it began.
    Gather,
    /// Choose a program that is to be treated as a game.
    AddGame,
    /// All sticky notes as a file, and those of another computer.
    NotesOut,
    NotesIn,
    /// Choose a sound for that one, or a picture.
    NoteSound(u32),
    NotePicture(u32),
    /// No more snapshots for Recall, and none of those there are.
    NoRecall,
    /// An app of Windows.
    Remove(smooth_core::debloat::Extra),
}
#[cfg(test)]
impl Deed {
    /// There is no way back from it, so it asks first.
    pub fn asks(self) -> bool {
        matches!(self, Deed::Restore | Deed::Reset | Deed::Clear(_) | Deed::GoBack | Deed::NoRecall | Deed::Remove(_))
    }
}

/// Which programs of Claude tell its limits. Claude Code has to be connected; the app is read as well then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Claude {
    Off,
    App,
    Code,
}

impl Act {
    /// Whether two buttons, one now and one a moment ago, mean the same thing. What only says "the third one" needs its name too.
    pub fn same(&self, name: &str, other: &Act, others: &str) -> bool {
        let on_or_off = match (self, other) {
            (Act::Wifi(_), Act::Wifi(_)) | (Act::Bluetooth(_), Act::Bluetooth(_)) | (Act::Autostart(_), Act::Autostart(_)) => true,
            (Act::Deed(Deed::Widget(_)), Act::Deed(Deed::Widget(_))) | (Act::Picture(_), Act::Picture(_)) | (Act::Fold(_), Act::Fold(_)) => true,
            (Act::Startup(Do::Switch(a, _)), Act::Startup(Do::Switch(b, _))) => a == b,
            (Act::Debloat(crate::debloat::Do::Switch(a, _)), Act::Debloat(crate::debloat::Do::Switch(b, _))) => a == b,
            (Act::StartPin(a, _), Act::StartPin(b, _)) | (Act::MuteApp(a, _), Act::MuteApp(b, _)) | (Act::Connect(a, _), Act::Connect(b, _)) => a == b,
            _ => false,
        };
        on_or_off || self == other && (name == others || !matches!(self, Act::Set(_) | Act::Result(_) | Act::Tray(_) | Act::TrayMenu(_)))
    }
    /// Or the same button with something else to do by now, such as a network that is connected.
    pub fn turned(&self, name: &str, other: &Act, others: &str) -> bool {
        name == others && std::mem::discriminant(self) != std::mem::discriminant(other)
    }
    /// The sticky note it belongs to.
    pub fn note(&self) -> Option<u32> {
        match self {
            Act::Field(Field::Sticky(id) | Field::StickyTime(id)) | Act::StickyTool(id, _) | Act::StickyDone(id, _) | Act::StickyDelete(id) | Act::StickyTick(id, _) => Some(*id),
            Act::StickyPicture(id, _) | Act::StickyColour(id, _) | Act::StickyLook(id, _) | Act::StickyPin(id, _) | Act::StickyList(id) => Some(*id),
            _ => None,
        }
    }
    /// It makes something go away, and the next thing takes its place.
    pub fn removes(&self) -> bool {
        matches!(self, Act::StashDelete(_) | Act::TodoDelete(..) | Act::EventDelete(..) | Act::NoteDismiss(_) | Act::StickyDelete(_) | Act::StickyDone(..) | Act::StickyPicture(..))
    }
}
/// What happens when something is clicked.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    None,
    /// Press a button of a call or an alarm: its key, and which button.
    CallPress(String, usize),
    /// Choose something for it first.
    CallChoose(String, usize),
    CallOpen(String),
    Open(What),
    Toggle(What),
    Close,
    App(String),
    Windows(String),
    Launch(String),
    Admin(String),
    /// A browser and its program: a window that keeps no history.
    Private(String, String),
    NewWindow(String),
    Pin(String),
    Unpin(String),
    StartPin(String, bool),
    Uninstall(String),
    HideApp(String),
    Desktop(os::desktops::Do),
    Startup(crate::startup::Do),
    Debloat(crate::debloat::Do),
    /// Remember the windows as they are, as a new layout or instead of this one.
    SaveLayout(Option<u32>),
    BringLayout(u32),
    /// Two apps side by side: the folder they are in.
    Pair(String),
    /// One of the buttons somebody has made.
    Button(u32),
    ChooseIcon(String),
    ResetIcon(String),
    CloseApp(String),
    EndTask(String),
    EndProcess(u32),
    /// Bring forward the program that runs from this file, or show what else can be done with it.
    Program(String),
    /// All of it.
    EndProgram(String),
    Window(isize),
    ShowDesktop,
    CloseWindow(isize),
    Media(os::media::Cmd),
    Timer(i64),
    Focus,
    TimerPause,
    TimerStop,
    Tab(Tab),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    /// The same, but the text written differently.
    PasteAs(u64, How),
    StashCopy(u64),
    /// Open a picture, which is at that path, to choose from the words in it.
    Words(String),
    /// Copy all of them at once.
    AllWords(String),
    /// The picture that is open like that. Pressing it chooses.
    Reading,
    /// Copy what was chosen in it, or everything.
    TakeWords(bool),
    /// Show it larger, or smaller.
    Zoom(bool),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    /// Forget what was written in this snippet since it was saved.
    SnippetBack(u64),
    /// Change how the chosen letters of a snippet look, or the next ones.
    Dress(smooth_core::rich::Change),
    /// Take the looks away again.
    Undress,
    /// The list in a window of its own, which stays.
    StashFloat,
    // The sticky notes: a new one, away with it, the last one back, and completed or not after all.
    StickyAdd,
    StickyDelete(u32),
    StickyBack,
    StickyDone(u32, bool),
    /// Open one of the tools of a note, or close it.
    StickyTool(u32, NoteTool),
    StickyColour(u32, u8),
    StickyLook(u32, smooth_core::stickies::Look),
    /// It is shown from that day on, or always.
    StickyDay(u32, Option<Date>),
    StickyRing(u32, Ring),
    /// So many months on in the calendar of a note.
    StickyMonth(i32),
    StickyTab(NoteTab),
    StickyWhich(smooth_core::stickies::Which),
    /// Older ones too.
    StickyMore,
    /// Only those with this tag, or all.
    StickyOnly(Option<String>),
    /// All tags to choose from, or one row of them.
    StickyTags(bool),
    /// The box at that letter of the text.
    StickyTick(u32, usize),
    /// Boxes for its lines, or none any more; a tag to write; before all others.
    StickyList(u32),
    StickyTag(u32),
    StickyPin(u32, bool),
    StickyEvery(u32, smooth_core::stickies::Every),
    StickySound(u32, String),
    /// Take that picture off it, or look at one.
    StickyPicture(u32, String),
    StickySee(String),
    /// A window of its own.
    StickyOut(u32, bool),
    StickyLock(u32, bool),
    /// Read what is locked.
    StickyRead,
    StickyCopy(u32),
    /// Show the window of the notes with this one, or 0.
    StickyGo(u32),
    /// The floating clock shows this one too.
    City(smooth_core::cities::City),
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    /// Put a copy of it into the folder of the user for pictures.
    SavePicture(u64),
    /// The next events of a day that has many.
    MoreEvents,
    /// Which one, and its text: the list may be another one by the time somebody lets go.
    TodoDone(usize, String),
    TodoDelete(usize, String),
    NoteOpen(u32),
    /// Show a thread of T3 Code.
    Agent(String),
    NoteDismiss(u32),
    NotesClear,
    CopyCode,
    Day(Date),
    Month,
    EventDelete(usize, OwnEvent),
    Field(Field),
    Submit(Field),
    Slide(Slide),
    Result(usize),
    Session(Session),
    Wifi(bool),
    RefreshWifi,
    Bluetooth(bool),
    Connect(String, bool),
    Disconnect,
    Output(String),
    Mixer,
    Mute,
    MuteApp(String, bool),
    Mode(os::power::Mode),
    Plan(u128),
    Tray(usize),
    TrayMenu(usize),
    Wallpaper(String),
    ScreenDay(i64),
    Url(String),
    /// Something on a disk, and whether it was shown as a folder.
    OpenFile(String, bool),
    /// Into a call.
    Join(String),
    Reveal(String),
    Copy(String),
    Town(Town),
    Set(Change),
    Autostart(bool),
    Claude(Claude),
    /// Ask for a new version now.
    LookForUpdate,
    Update,
    ColorPicker,
    Quit,
    RestartExplorer,
    Deed(Deed),
    /// Show the picture of the screen in the manager, or put it away.
    Picture(bool),
    /// Make the small widget a small island, or not.
    Fold(bool),
    /// What floats is as large again as it came.
    Unstretch,
    /// Take back the last step of arranging the bar, or do it once more.
    Undo,
    Redo,
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconRef {
    Glyph(char),
    App(String),
    File(String),
}

#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: IconRef,
    pub act: Act,
    pub kind: &'static str,
    /// Further things to do: glyph, name, action.
    pub more: Vec<(char, &'static str, Act)>,
    pub score: i32,
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub total: i64,
    pub ends: Instant,
    pub paused: Option<Duration>,
    pub focus: bool,
}
impl Timer {
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| self.ends.saturating_duration_since(Instant::now()))
    }
}

/// Something the pill says for a few seconds.
#[derive(Clone, Debug)]
pub struct Toast {
    pub note: os::notify::Note,
    pub until: Instant,
    /// Where a click leads.
    pub to: To,
}
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Whoever sent it.
    Sender,
    /// A thread of T3 Code.
    Thread(String),
    Update,
    /// The window of the notes.
    Stickies,
}

/// What is known about new versions.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The newest one, which may be the one that is running.
    pub release: Option<Release>,
    pub stage: Stage,
    /// When GitHub answered last, in local time.
    pub looked: Option<i64>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Rest,
    Looking,
    Fetching(f32),
    /// In place; this copy is about to end.
    Ready,
    Failed(String),
}
impl Update {
    /// A version newer than this one.
    pub fn newer(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > Version::own())
    }
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Fetching(_) | Stage::Ready)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    pub until: Instant,
}

/// A screenshot the pill has on offer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub id: u64,
    pub until: Instant,
    /// Its picture is still on the way there.
    pub away: bool,
}

/// The event that comes next.
#[derive(Clone, Debug, PartialEq)]
pub struct Next {
    pub start: i64,
    pub title: String,
    /// The link to its call, when it is time for it.
    pub join: Option<String>,
}
/// So long before a call starts it can be joined, in seconds.
const JOIN: i64 = 600;
/// So long after it has begun the pill still offers it to those who are late, and shows anything else.
const LATE: i64 = 900;
const BEGUN: i64 = 300;
/// One line of a day in the calendar.
#[derive(Clone, Debug)]
pub struct Entry {
    pub start: i64,
    pub end: i64,
    pub title: String,
    pub place: String,
    /// Which one of the user's own it is.
    pub own: Option<usize>,
    /// The sticky note it stands for.
    pub note: Option<u32>,
    pub link: Option<String>,
}

/// What the pill is showing while closed; the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Pill {
    /// Agents that wait or work, when there is nothing else to tell.
    Agents,
    Volume,
    Toast,
    /// It waits for an answer.
    Call,
    Shot,
    Code,
    Timer,
    Media,
    /// When it starts, and its title.
    Next(Next),
    Idle,
}

/// How the bar was put together at one moment.
#[derive(Clone, Debug)]
pub struct Arranged {
    pub bar: smooth_core::config::Bar,
    pub order: Vec<String>,
    profile: Option<u32>,
}
impl Arranged {
    fn same(&self, o: &Arranged) -> bool {
        self.bar == o.bar && same_order(&self.order, &o.order)
    }
}

pub struct State {
    pub cfg: Config,
    pub look: os::util::SystemLook,
    pub pal: Palette,
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    pub user: String,

    pub apps: Vec<os::apps::App>,
    pub wins: Vec<os::wins::Win>,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    pub names: HashMap<String, String>,
    pub active: isize,
    pub attention: HashSet<isize>,
    pub tasks: Vec<Task>,
    pub order: Vec<String>,
    pub taskbar_pins: Vec<String>,
    /// The same pins as Windows keeps them.
    pub shortcuts: Vec<smooth_core::tasks::Shortcut>,
    pub icons: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<HashSet<String>>,

    pub track: Option<os::media::Track>,
    pub players: Vec<os::media::Player>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    pub levels: [f32; os::audio::BANDS],
    pub sound: os::audio::Sound,
    pub mixer: bool,
    pub net: os::net::Net,
    pub battery: Option<os::power::Battery>,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,
    pub desktops: os::desktops::Desktops,

    pub stats: os::stats::Stats,
    pub cpu: VecDeque<f32>,
    /// The same of the graphics card.
    pub gpu: VecDeque<f32>,
    pub traffic: VecDeque<(f32, f32)>,
    pub top: Vec<os::stats::Process>,
    /// This Windows can tell which program uses the network.
    pub net_shares: bool,

    pub notes: Vec<os::notify::Note>,
    pub notes_denied: bool,
    pub toast: Option<Toast>,
    /// Calls, alarms and reminders that nobody has answered yet. The last one is the newest.
    pub calls: Vec<os::calls::Call>,
    /// Sticky notes whose time has come. They wait until the calls are answered; the last one is the first to be shown.
    pub rings: Vec<os::calls::Call>,
    /// The link to the video call that was joined last, and when.
    pub joined: Option<(String, i64)>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    /// The picture that is open to choose from the words in it.
    pub reader: Option<crate::views::words::Reader>,
    pub volume_until: Option<Instant>,
    pub tray: Vec<os::tray::Icon>,
    /// The pin of the tray icon on the pointer.
    pub carried: Option<String>,
    /// The app or folder on the pointer, between the bar and the panel with those that found no room there.
    pub moving: Option<String>,
    /// The one it would go into now.
    pub onto: Option<String>,

    pub weather: Option<Weather>,
    pub towns: Vec<Town>,
    /// What was looked for when they were found.
    pub towns_for: String,
    /// The snippet whose name and text are in the drafts, 0 for a new one.
    pub writing: Option<u64>,
    /// What was written in others and not saved.
    pub unsaved_snippets: HashMap<u64, ([TextBox; 2], Sheet)>,
    /// How its text looks, now and as it was saved.
    pub sheet: Sheet,
    pub saved_sheet: Option<Rc<Rich>>,
    /// The looks of what was copied, as far as somebody has seen them.
    pub glances: RefCell<HashMap<String, Option<Rc<Sheet>>>>,
    /// Those that were looked for and are not there yet.
    pub asked: RefCell<Vec<String>>,
    /// What was pasted into the snippet and has only its letters so far: its number, and where it is.
    laying: Vec<(u64, (usize, usize))>,
    /// The text these places are in, and the last number.
    laid: (String, u64),
    /// Somebody has leafed through the events of the day.
    pub events_at: Option<usize>,
    pub events: Vec<Event>,
    pub own: Vec<OwnEvent>,
    pub todos: Vec<Todo>,
    pub stash: Stash,
    pub stickies: smooth_core::stickies::Stickies,
    pub screen: ScreenTime,
    pub accounts: Vec<Plan>,
    pub found: crate::jobs::Found,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    pub wallpaper: Option<Rc<Bitmap>>,
    pub wallpapers: Vec<String>,
    pub recent: Vec<(String, String)>,
    pub timer: Option<Timer>,

    // The interface itself.
    pub tab: Tab,
    pub day: Date,
    pub month: bool,
    pub drafts: BTreeMap<Field, TextBox>,
    pub field: Option<Field>,
    pub results: Vec<Hit>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    pub screen_day: i64,
    pub wifi_ask: Option<String>,
    pub switch: Vec<isize>,
    pub monitor: isize,
    /// The main one of the screens with a bar.
    pub main: isize,
    pub claude_ready: bool,
    pub autostart: bool,
    /// What starts with Windows, while its page is open and once it is read.
    pub startup: Option<Vec<smooth_core::startup::Entry>>,
    /// The same for what Windows does for its maker.
    pub debloat: Option<crate::debloat::Found>,
    /// Who finds files, once somebody has looked at the page that says so.
    pub finder: Option<smooth_core::files::Finder>,
    pub desk: Desk,
    /// The bar is being put together.
    pub arranging: bool,
    /// What was done to it since.
    pub undo: Undo<Arranged>,
    /// What the picture in the manager shows.
    pub model: Option<Box<State>>,
}

impl State {
    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = smooth_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: Palette::new(true, accent, cfg.look.tint),
            cfg,
            look,
            accent,
            now,
            user: String::new(),
            apps: vec![],
            wins: vec![],
            owner: Default::default(),
            names: Default::default(),
            active: 0,
            attention: Default::default(),
            agents: None,
            tasks: vec![],
            order: vec![],
            taskbar_pins: vec![],
            shortcuts: vec![],
            icons: Default::default(),
            wanted: Default::default(),
            track: None,
            players: vec![],
            cover: None,
            levels: Default::default(),
            sound: Default::default(),
            mixer: false,
            net: Default::default(),
            battery: None,
            screens: vec![],
            mode: None,
            plans: vec![],
            in_use: Default::default(),
            desktops: Default::default(),
            stats: Default::default(),
            cpu: Default::default(),
            gpu: Default::default(),
            traffic: Default::default(),
            top: vec![],
            net_shares: os::stats::counts_network(),
            notes: vec![],
            notes_denied: false,
            toast: None,
            calls: vec![],
            rings: vec![],
            joined: None,
            code: None,
            shot: None,
            reader: None,
            volume_until: None,
            tray: vec![],
            carried: None,
            moving: None,
            onto: None,
            weather: None,
            towns: vec![],
            towns_for: String::new(),
            writing: None,
            unsaved_snippets: HashMap::new(),
            sheet: Sheet::default(),
            saved_sheet: None,
            glances: Default::default(),
            asked: Default::default(),
            laying: vec![],
            laid: Default::default(),
            events_at: None,
            events: vec![],
            own: vec![],
            todos: vec![],
            stash: Default::default(),
            stickies: Default::default(),
            screen: Default::default(),
            accounts: vec![],
            found: Default::default(),
            github: vec![],
            update: Update::default(),
            wallpaper: None,
            wallpapers: vec![],
            recent: vec![],
            timer: None,
            tab: Tab::Stash,
            day: Date::of(now),
            month: false,
            drafts: Default::default(),
            field: None,
            results: vec![],
            clips: vec![],
            sort: Sort::All,
            selected: 0,
            screen_day: 0,
            wifi_ask: None,
            switch: vec![],
            monitor: 0,
            main: 0,
            claude_ready: false,
            autostart: false,
            startup: None,
            debloat: None,
            finder: None,
            desk: Desk::default(),
            arranging: false,
            undo: Undo::default(),
            model: None,
        }
    }
    /// Look at the bar while it is being put together. `done`: nothing is being dragged, so this is where a step ends.
    pub fn watch_arranging(&mut self, done: bool) {
        if !self.arranging {
            return self.undo.end();
        }
        let now = Arranged { bar: self.cfg.bar.clone(), order: self.order.clone(), profile: self.cfg.profiles.now };
        // Each profile has a bar of its own.
        if self.undo.now().is_none_or(|was| was.profile != now.profile) {
            self.undo.begin(now);
        } else if done {
            self.undo.look(now, Arranged::same);
        }
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    pub fn h24(&self) -> bool {
        use smooth_core::config::Clock;
        match self.cfg.general.clock {
            Clock::Auto => self.look.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        }
    }
    pub fn clock(&self, minutes: i64) -> String {
        smooth_core::date::clock(minutes, self.h24())
    }
    /// Whatever the settings say about it otherwise.
    pub fn clock_as(&self, minutes: i64, h24: bool) -> String {
        smooth_core::date::clock(minutes, h24)
    }
    /// Name and text of a snippet as they were saved. Nobody knows this one: `None`.
    fn saved_snippet(&self, id: u64) -> Option<[TextBox; 2]> {
        let i = self.stash.get(id)?;
        let smooth_core::stash::StashKind::Text(t) = &i.kind else { return None };
        let styled = self.saved_sheet.as_ref().map(|r| r.text());
        Some([Field::SnippetName.with(&i.name), Field::Snippet.with(styled.as_ref().unwrap_or(t))])
    }
    /// Whether there is something in the drafts that is not in the snippet.
    pub fn snippet_changed(&self, id: u64) -> bool {
        // Nobody has changed what is not there yet.
        let looks = match (&self.sheet.rich, &self.saved_sheet) {
            (None, _) if self.sheet.waits.is_some() => false,
            (Some(a), Some(b)) => !Rc::ptr_eq(a, b) && a != b,
            (a, b) => a.is_some() != b.is_some(),
        };
        self.saved_snippet(id).is_some_and(|s| looks || s[0].text != self.draft(Field::SnippetName) || s[1].text != self.draft(Field::Snippet))
    }
    /// Have ready what a snippet says. What was written and not saved is still there, in this one and in the others.
    /// `saved`: its looks, if it has any.
    pub fn begin_snippet(&mut self, id: u64, saved: Option<Rc<Rich>>) {
        if let Some(was) = self.writing.replace(id) {
            let new = was == 0 && !(self.draft(Field::SnippetName).is_empty() && self.draft(Field::Snippet).is_empty());
            if new || self.snippet_changed(was) {
                let both = [Field::SnippetName, Field::Snippet].map(|f| self.drafts.get(&f).cloned().unwrap_or_default());
                let sheet = std::mem::take(&mut self.sheet);
                self.unsaved_snippets.insert(was, (both, sheet));
            } else {
                self.unsaved_snippets.remove(&was);
            }
        }
        let stash = &self.stash;
        self.unsaved_snippets.retain(|k, _| *k == 0 || stash.get(*k).is_some());
        self.laying.clear();
        self.saved_sheet = saved;
        let saved = || Some((self.saved_snippet(id)?, Sheet::of(self.saved_sheet.clone())));
        let ([name, text], sheet) = self.unsaved_snippets.get(&id).cloned().or_else(saved).unwrap_or_default();
        self.sheet = sheet;
        self.drafts.insert(Field::SnippetName, name);
        self.drafts.insert(Field::Snippet, text);
    }
    /// The looks of the snippet were asked for. Until they are there it shows its letters.
    pub fn await_sheet(&mut self, id: u64) {
        if !self.unsaved_snippets.contains_key(&id) {
            self.sheet.waits = Some(self.draft(Field::Snippet).into());
        }
    }
    /// Here they are, or there are none. Somebody may have written something already. Tells whether it looks different now.
    pub fn sheet_came(&mut self, id: u64, styled: &str, new: Option<Ready>) -> bool {
        if self.writing != Some(id) || self.stash.get(id).is_none_or(|i| i.styled != styled) {
            return false;
        }
        let was = self.sheet.waits.take();
        let Some(mut new) = new.map(Sheet::from) else { return was.is_some() };
        self.saved_sheet = new.rich.clone();
        let (Some(was), Some(saved), Some(t)) = (was, new.rich.clone(), self.drafts.get_mut(&Field::Snippet)) else { return true };
        let (mut r, same) = ((*saved).clone(), t.text == *was);
        let caret = r.catch_up(&was, &t.text, t.caret).unwrap_or_else(|| if same { t.caret } else { r.follow(&t.text, t.caret).1 });
        if !same {
            new.set(Some(Rc::new(r)));
        }
        let open = t.preedit.take();
        *t = Field::Snippet.with(new.text());
        t.place(caret, false);
        t.preedit = open;
        self.sheet = new;
        self.follow_laying();
        true
    }
    /// Whether looks are still on their way into the snippet.
    pub fn sheet_waits(&self) -> bool {
        self.sheet.waits.is_some() || !self.laying.is_empty()
    }
    /// A text comes in the place of what is chosen, and its looks later, under the number this gives back. `None`: there is no room for all of it.
    pub fn lay_letters(&mut self, text: &str) -> Option<u64> {
        let t = self.drafts.entry(Field::Snippet).or_insert_with(|| Field::Snippet.with(""));
        let (from, long) = (t.selection().0, smooth_core::edit::lines(text).chars().count());
        t.insert(text);
        let fits = t.caret == from + long;
        self.follow_sheet();
        self.laid = (self.draft(Field::Snippet).into(), self.laid.1 + 1);
        fits.then(|| {
            self.laying.push((self.laid.1, (from, from + long)));
            self.laid.1
        })
    }
    /// Whether that is still where it was pasted, and as it was.
    pub fn lays(&mut self, n: u64) -> bool {
        self.follow_laying();
        self.laying.iter().any(|l| l.0 == n)
    }
    /// The looks of something that was pasted, or there are none. Tells whether it looks different now.
    pub fn lay_looks(&mut self, n: u64, new: Option<Ready>) -> bool {
        self.follow_laying();
        let Some(i) = self.laying.iter().position(|l| l.0 == n) else { return false };
        let (_, (a, b)) = self.laying.remove(i);
        new.is_some_and(|new| self.lay(a, b, Sheet::from(new)))
    }
    /// Keep the places of what was pasted where they are in the text.
    fn follow_laying(&mut self) {
        let now = self.drafts.get(&Field::Snippet).map_or("", |t| t.text.as_str());
        if self.laying.is_empty() || now == self.laid.0 {
            return;
        }
        self.laying.retain_mut(|l| match smooth_core::edit::moved(l.1, &self.laid.0, now) {
            Some(at) => {
                l.1 = at;
                true
            }
            None => false,
        });
        self.laid.0 = now.into();
    }
    /// The text of the snippet was changed. Its looks go with it.
    pub fn follow_sheet(&mut self) {
        self.follow_looks();
        self.follow_laying();
    }
    fn follow_looks(&mut self) {
        let (Some(rich), Some(t)) = (self.sheet.rich.clone(), self.drafts.get_mut(&Field::Snippet)) else { return };
        if t.text == self.sheet.text() {
            return;
        }
        let mut r = (*rich).clone();
        let ((a, b), caret) = r.follow(&t.text, t.caret);
        let text = r.text();
        // After a new line they are still for the next letter.
        if text.chars().skip(a).take(b - a).any(|c| c != '\n') {
            for c in std::mem::take(&mut self.sheet.next) {
                r.change(a, b, &c);
            }
        }
        if text != t.text {
            let open = t.preedit.take();
            *t = Field::Snippet.with(&text);
            t.place(caret, false);
            t.preedit = open;
        }
        // Whoever takes everything away begins with nothing.
        let left = !text.is_empty() || t.composing();
        self.sheet.set(left.then(|| Rc::new(r)));
    }
    fn sheet_or_plain(&self) -> Rich {
        self.sheet.rich.as_deref().cloned().unwrap_or_else(|| Rich::plain(self.draft(Field::Snippet)))
    }
    /// The chosen letters are to look like that, or the next ones.
    pub fn dress_snippet(&mut self, c: smooth_core::rich::Change) {
        let (a, b) = self.drafts.entry(Field::Snippet).or_default().selection();
        let mut r = self.sheet_or_plain();
        if a != b {
            r.change(a, b, &c);
        } else {
            let next = &mut self.sheet.next;
            next.retain(|n| std::mem::discriminant(n) != std::mem::discriminant(&c));
            next.push(c);
            if self.sheet.rich.is_some() {
                return;
            }
        }
        self.sheet.set(Some(Rc::new(r)));
    }
    /// The chosen letters are to look like nothing in particular, or all of them.
    pub fn undress_snippet(&mut self) {
        self.sheet.next.clear();
        let (Some(rich), Some(t)) = (self.sheet.rich.clone(), self.drafts.get_mut(&Field::Snippet)) else { return };
        // What is still to come would only bring them back.
        self.laying.clear();
        let (a, b) = t.selection();
        if a == b || b - a == t.len() {
            let mut plain = Field::Snippet.with(&rich.letters());
            plain.place(t.caret.min(plain.len()), false);
            *t = plain;
            return self.sheet.set(None);
        }
        let mut r = (*rich).clone();
        r.undress(a, b);
        self.sheet.set(Some(Rc::new(r)));
    }
    /// Something with looks comes in the place of what is chosen.
    #[cfg(test)]
    pub fn lay_in_snippet(&mut self, new: Rich) {
        let t = self.drafts.entry(Field::Snippet).or_default();
        let (a, b) = t.selection();
        t.place(b, false);
        self.lay(a, b, Sheet::of(Some(Rc::new(new))));
    }
    /// It comes in the place of these letters, if there is room for it.
    fn lay(&mut self, a: usize, b: usize, new: Sheet) -> bool {
        let (Some(rich), more) = (new.rich.clone(), new.text().chars().count()) else { return false };
        let t = self.drafts.entry(Field::Snippet).or_insert_with(|| Field::Snippet.with(""));
        let (len, caret) = (t.len(), t.caret);
        if len - (b - a) + more > smooth_core::edit::LONGEST {
            return false;
        }
        let open = t.preedit.take();
        self.sheet.meet(&new);
        // In an empty one it is as if it had been copied there.
        let (r, end) = if b - a == len {
            (rich, more)
        } else {
            let mut r = self.sheet_or_plain();
            let at = r.replace(a, b, "").0;
            let end = r.put(at, &rich);
            (Rc::new(r), end)
        };
        self.sheet.set(Some(r));
        let mut t = Field::Snippet.with(self.sheet.text());
        // Somebody may have gone on writing behind it, or before it.
        let at = if caret > b {
            (caret + t.len()).saturating_sub(len)
        } else if caret > a || caret == b {
            end
        } else {
            caret
        };
        t.place(at, false);
        t.preedit = open;
        self.drafts.insert(Field::Snippet, t);
        self.follow_laying();
        true
    }
    /// It is saved, or what was written is not wanted.
    pub fn end_snippet(&mut self, id: u64) {
        self.unsaved_snippets.remove(&id);
        self.writing = None;
    }
    pub fn draft(&self, f: Field) -> &str {
        self.drafts.get(&f).map_or("", |t| t.text.as_str())
    }
    /// Which of the listed clips to begin with: the one copied last. Those kept for good stand above
    /// it. In a search the best is always the first.
    pub fn newest(&self) -> usize {
        let kept = |id: &u64| self.stash.get(*id).is_some_and(|i| i.pinned);
        self.clips.iter().position(|id| !kept(id)).filter(|_| self.draft(Field::Clips).trim().is_empty()).unwrap_or(0)
    }
    /// The picture for an app or file, or nothing yet; a missing one is asked for.
    pub fn icon(&self, key: &str) -> Option<Rc<Bitmap>> {
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => i.clone(),
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender(&self, n: &os::notify::Note) -> String {
        let (id, name) = (&n.aumid, &n.app);
        let under = |a: &str| id.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
        let app = self.apps.iter().find(|a| a.id == *id).or_else(|| self.apps.iter().filter(|a| under(&a.id)).max_by_key(|a| a.id.len()));
        app.or_else(|| self.apps.iter().find(|a| !name.is_empty() && a.name == *name)).map_or(id, |a| &a.id).clone()
    }
    pub fn button_name(&self, b: &smooth_core::buttons::Button) -> String {
        use smooth_core::buttons::{name, Does};
        match b.does {
            _ if !b.name.is_empty() => b.name.clone(),
            _ if b.target.is_empty() => smooth_core::i18n::tr("New button").into(),
            Does::App => self.app_name(&b.target),
            d => name(d, &b.target),
        }
    }
    pub fn app_name(&self, id: &str) -> String {
        if let Some(f) = self.cfg.bar.folder(id) {
            if f.name.is_empty() && f.is_pair() {
                return f.apps.iter().map(|a| self.app_name(a)).collect::<Vec<_>>().join(" + ");
            }
            return if f.name.is_empty() { smooth_core::i18n::tr("Folder").into() } else { f.name.clone() };
        }
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn profile_name(&self, id: u32) -> String {
        match self.cfg.profiles.get(id) {
            Some(p) if !p.name.is_empty() => p.name.clone(),
            _ => smooth_core::i18n::tr("Profile {}").replace("{}", &id.to_string()),
        }
    }
    pub fn pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// Whether the bar of a screen leaves out what is on the others.
    fn own_only(&self, monitor: isize) -> bool {
        let b = &self.cfg.bar;
        b.all_screens && (b.apps_on == AppsOn::Own || b.apps_on == AppsOn::MainAndOwn && monitor != self.main)
    }
    /// The app buttons of one screen. A folder has one for all that is in it.
    pub fn tasks_on(&self, monitor: isize) -> Vec<Task> {
        smooth_core::tasks::gather(self.apps_on(monitor), &self.cfg.bar.folders)
    }
    /// The apps of one screen, wherever they are on its bar.
    fn apps_on(&self, monitor: isize) -> Vec<Task> {
        if !self.own_only(monitor) {
            return self.tasks.clone();
        }
        smooth_core::tasks::only(&self.tasks, monitor == self.main, |h| self.wins.iter().any(|w| w.hwnd == h && w.monitor == monitor))
    }
    /// The app of a program, if one of its windows is open.
    pub fn app_of(&self, exe: &str) -> Option<&String> {
        self.wins.iter().find(|w| w.exe.eq_ignore_ascii_case(exe)).and_then(|w| self.owner.get(&w.hwnd))
    }
    /// What is in a folder, in the order it has there.
    pub fn tasks_in(&self, folder: &str, monitor: isize) -> Vec<Task> {
        let mut all = self.apps_on(monitor);
        let place = |t: &Task| self.cfg.bar.folder(folder)?.apps.iter().position(|a| *a == t.id);
        all.retain(|t| place(t).is_some());
        all.sort_by_key(place);
        all
    }
    /// The windows an app button of that screen stands for, front to back. If they are all elsewhere, those.
    pub fn windows_on(&self, id: &str, monitor: isize) -> Vec<&os::wins::Win> {
        let all: Vec<_> = self.wins.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id)).collect();
        let own: Vec<_> = all.iter().copied().filter(|w| w.monitor == monitor).collect();
        if own.is_empty() || !self.own_only(monitor) {
            all
        } else {
            own
        }
    }
    /// The call, alarm or note the pill shows until somebody answers.
    pub fn ringing(&self) -> Option<&os::calls::Call> {
        self.calls.last().or(self.rings.last())
    }
    /// Whether that note is locked, and nobody has opened it.
    pub fn hidden(&self, id: u32) -> bool {
        !self.desk.notes.open && self.stickies.get(id).is_some_and(|s| s.locked)
    }
    /// The typeface and the weight of what is written in a field.
    pub fn letters(&self, f: Field) -> (&'static str, u16) {
        if f == Field::Snippet && self.sheet.rich.is_some() {
            return (crate::sheet::FACE, 400);
        }
        let look = if let Field::Sticky(id) = f { self.stickies.get(id).map(|s| s.look) } else { None };
        look.map_or(("", 400), |l| (l.hand.family(), l.weight()))
    }
    /// How the parts of what is written in a field look, if it is that wide.
    pub fn spans(&self, f: Field, wide: f32) -> Rc<Vec<smooth_compose::painter::Span>> {
        if f != Field::Snippet {
            return Default::default();
        }
        if self.sheet.rich.is_none() {
            let t = self.drafts.get(&f);
            return crate::sheet::plain(&t.map(|t| if self.field == Some(f) { t.display_text() } else { t.text.clone() }).unwrap_or_default());
        }
        let open = self.drafts.get(&f).filter(|_| self.field == Some(f)).and_then(TextBox::preedit_range);
        self.sheet.spans(wide, open.map(|(a, b)| (a, b - a)))
    }
    /// How a copied text looks, by the name it is kept under. It is read elsewhere, and there is nothing to see of it until then.
    pub fn glance(&self, id: &str) -> Option<Rc<Sheet>> {
        if id.is_empty() {
            return None;
        }
        let mut all = self.glances.borrow_mut();
        if let Some(s) = all.get(id) {
            return s.clone();
        }
        if all.len() > 12 {
            all.clear();
        }
        all.insert(id.into(), None);
        self.asked.borrow_mut().push(id.into());
        None
    }
    /// How the chosen letters of the snippet look, or the next one that is written.
    pub fn look_of_snippet(&self) -> smooth_core::rich::Look {
        let t = self.drafts.get(&Field::Snippet).cloned().unwrap_or_default();
        let (a, b) = t.selection();
        let plain = || smooth_core::rich::Rich::plain("").at(0);
        let l = self.sheet.rich.as_ref().map_or_else(plain, |r| if a == b { r.at(a) } else { r.of(a, b) });
        smooth_core::rich::changed(l, if a == b { &self.sheet.next } else { &[] })
    }
    pub fn pill(&self) -> Pill {
        let now = Instant::now();
        let toast = self.toast.as_ref().map(|t| t.until).filter(|t| *t > now);
        let shot = self.shot.map(|s| s.until).filter(|t| *t > now);
        if self.volume_until.is_some_and(|t| t > now) {
            Pill::Volume
        } else if shot.is_some() && shot > toast {
            // Of these two whichever came last.
            Pill::Shot
        } else if toast.is_some() {
            Pill::Toast
        } else if self.ringing().is_some() {
            Pill::Call
        } else if self.code.as_ref().is_some_and(|c| c.until > now) {
            Pill::Code
        } else if let Some(e) = self.next_event().filter(|e| e.start - self.now <= 60 * if self.timer.is_some() { 5 } else { 10 }) {
            // Music and a timer can wait; an appointment does not.
            Pill::Next(e)
        } else if self.timer.is_some() {
            Pill::Timer
        } else if self.track.as_ref().is_some_and(|t| t.playing) {
            Pill::Media
        } else if let Some(e) = self.next_event() {
            Pill::Next(e)
        } else if !self.busy_agents().is_empty() {
            Pill::Agents
        } else if self.track.is_some() {
            Pill::Media
        } else {
            Pill::Idle
        }
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.name.starts_with("T3 Code"))
    }
    /// The agents that wait for the user, or else those at work, if that is of interest.
    pub fn busy_agents(&self) -> Vec<&Agent> {
        let all = || self.agents.iter().flatten();
        let waiting: Vec<_> = all().filter(|a| a.phase.waits()).collect();
        if waiting.is_empty() && self.cfg.alerts.agents == Agents::All {
            all().filter(|a| a.phase == Phase::Working).collect()
        } else {
            waiting
        }
    }
    /// Whether the app plays something, as far as it says so.
    pub fn plays(&self, id: &str) -> bool {
        let windows = self.wins.iter().filter_map(|w| Some((self.owner.get(&w.hwnd)?.as_str(), w.aumid.as_str(), w.exe.as_str())));
        self.players.iter().any(|p| p.playing && smooth_core::tasks::media_owner(&p.app, windows.clone()) == Some(id))
    }
    /// Windows come and go while somebody looks for one. Those that are gone leave the switcher, and the chosen one stays chosen.
    pub fn switch_among(&mut self, there: impl Fn(isize) -> bool) {
        let chosen = self.switch.get(self.selected).copied();
        self.switch.retain(|h| there(*h));
        let at = self.switch.iter().position(|h| Some(*h) == chosen);
        self.selected = at.unwrap_or(self.selected.min(self.switch.len().saturating_sub(1)));
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        t.windows.iter().any(|w| self.attention.contains(w)) || !t.windows.is_empty() && self.t3().is_some_and(|a| a.id == t.id) && self.agents.iter().flatten().any(|a| a.phase.waits())
    }
    /// The call that can be joined now, and otherwise the first event starting within the hour, own ones included.
    fn next_event(&self) -> Option<Next> {
        let events = self.events.iter().filter(|e| !e.all_day).map(|e| (e.start, e.end - e.start, &e.title, &e.link));
        // Of an own one only the beginning is known.
        let own = self.own.iter().filter(|e| e.timed()).map(|e| (e.start, LATE, &e.title, &None));
        let soon = events.chain(own).filter(|e| (self.now - LATE..=self.now + 3600).contains(&e.0));
        let soon: Vec<_> = soon.map(|(start, long, title, link)| (start, long, title, link.clone().or_else(|| meet::link(title)))).collect();
        let joined = |l: &String| self.joined.as_ref().is_some_and(|j| j.0 == *l && self.now - j.1 < 3600);
        let open = |start: i64, long: i64, link: &Option<String>| {
            let late = link.as_ref().map(|l| if joined(l) { BEGUN } else { long.clamp(BEGUN, LATE) });
            late.is_some_and(|late| (-late..=JOIN).contains(&(start - self.now)))
        };
        // Something without a link at the same time does not take the button away.
        let call = soon.iter().filter(|e| open(e.0, e.1, &e.3)).min_by_key(|e| (e.0 - self.now).abs());
        let (start, _, title, link) = call.or_else(|| soon.iter().filter(|e| e.0 >= self.now - BEGUN).min_by_key(|e| e.0))?;
        let title = link.as_ref().map_or_else(|| title.to_string(), |l| meet::without(title, l));
        Some(Next { start: *start, title, join: link.clone().filter(|_| call.is_some()) })
    }
    /// Events of one day, own ones included, in order.
    pub fn agenda(&self, day: Date) -> Vec<Entry> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let mut v: Vec<_> = self
            .events
            .iter()
            .filter(|e| e.start < b && e.end.max(e.start + 1) > a)
            .map(|e| Entry {
                start: if e.all_day { a } else { e.start },
                end: if e.all_day { b } else { e.end },
                title: e.title.clone(),
                place: e.place.clone(),
                own: None,
                note: None,
                link: e.link.clone(),
            })
            .collect();
        v.extend(self.own.iter().enumerate().filter(|(_, e)| e.start >= a && e.start < b).map(|(i, e)| {
            let link = meet::link(&e.title);
            let title = link.as_ref().map_or_else(|| e.title.clone(), |l| meet::without(&e.title, l));
            Entry { start: e.start, end: e.start, title, place: String::new(), own: Some(i), note: None, link }
        }));
        v.extend(self.stickies.on(day).into_iter().map(|s| {
            let (start, end) = s.time_on(day).map_or((a, b), |at| (at, at));
            Entry { start, end, title: crate::notes::title(s), place: String::new(), own: None, note: Some(s.id), link: None }
        }));
        v.sort_by(|a, b| a.start.cmp(&b.start).then(a.title.cmp(&b.title)));
        v
    }
    /// The part of the agenda that is on show, from which one on. A day begins with what has not ended yet.
    pub fn events_from(&self) -> usize {
        let list = self.agenda(self.day);
        let last = list.len().saturating_sub(EVENTS);
        let now = if self.day == self.today() { self.now } else { i64::MIN };
        // Of an own event only the beginning is known.
        self.events_at.unwrap_or_else(|| list.iter().position(|e| e.end.max(e.start + 900) > now).unwrap_or(last)).min(last)
    }
    /// And after a click for more. After the last ones come the first.
    pub fn more_events(&mut self) {
        let (from, n) = (self.events_from(), self.agenda(self.day).len());
        self.events_at = Some(if from + EVENTS < n { from + EVENTS } else { 0 });
    }
    pub fn unread(&self) -> usize {
        self.notes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_second_screen_shows_what_is_on_it() {
        let _english = crate::render::english();
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.main = 1;
        for (hwnd, id, monitor) in [(10, "a", 1), (11, "a", 2), (12, "b", 1)] {
            st.wins.push(os::wins::Win { hwnd, title: "x".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: false, monitor });
            st.owner.insert(hwnd, id.into());
        }
        let task = |id: &str, windows: &[isize], pinned| Task { id: id.into(), windows: windows.to_vec(), pinned };
        st.tasks = vec![task("pin", &[], true), task("a", &[10, 11], false), task("b", &[12], false)];
        let shown = |st: &State, m| st.tasks_on(m).iter().map(|t| format!("{}{}", t.id, t.windows.len())).collect::<Vec<_>>().join(" ");
        let windows = |st: &State, id, m| st.windows_on(id, m).iter().map(|w| w.hwnd).collect::<Vec<_>>();
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "pin0 a2 b1".into()));
        st.cfg.bar.apps_on = AppsOn::MainAndOwn;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "a1".into()));
        assert_eq!((windows(&st, "a", 1), windows(&st, "a", 2)), (vec![10, 11], vec![11]));
        assert_eq!(windows(&st, "b", 2), [12], "better the one elsewhere than a second one");
        st.cfg.bar.apps_on = AppsOn::Own;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a1 b1".into(), "a1".into()));
        // With a single bar nothing may go missing.
        st.cfg.bar.all_screens = false;
        assert_eq!(shown(&st, 1), "pin0 a2 b1");
    }
    #[test]
    fn a_window_that_closes_leaves_the_switcher() {
        let _english = crate::render::english();
        let mut st = crate::render::demo(true, None, None);
        (st.switch, st.selected) = (vec![1, 2, 3, 4], 2);
        st.switch_among(|h| h != 1);
        assert_eq!((st.switch.clone(), st.selected), (vec![2, 3, 4], 1), "the chosen one is still the third");
        st.switch_among(|h| h != 3);
        assert_eq!((st.switch.clone(), st.selected), (vec![2, 4], 1));
        st.switch_among(|h| h == 2);
        assert_eq!((st.switch.clone(), st.selected), (vec![2], 0));
        st.switch_among(|_| false);
        assert_eq!((st.switch.len(), st.selected), (0, 0));
    }
    fn next(start: i64, title: &str) -> Pill {
        Pill::Next(Next { start, title: title.into(), join: None })
    }
    #[test]
    fn a_call_can_be_joined_around_the_time_it_starts() {
        let _english = crate::render::english();
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        let zoom = "https://zoom.us/j/1";
        st.events = vec![Event { title: "Standup".into(), place: String::new(), start: d.at(600), end: d.at(660), all_day: false, link: Some(zoom.into()) }];
        let mut join = |minute: i64| {
            st.now = d.at(minute);
            match st.pill() {
                Pill::Next(n) => (n.title, n.join),
                _ => Default::default(),
            }
        };
        assert_eq!(join(570), ("Standup".into(), None), "too early");
        assert_eq!([join(590), join(600), join(605)].map(|n| n.1.as_deref() == Some(zoom)), [true; 3]);
        assert_eq!((join(615).1.as_deref(), join(616)), (Some(zoom), Default::default()));
        // One of your own, written down with its link.
        (st.events, st.own) = (vec![], vec![OwnEvent::new(format!("Call Ola {zoom}"), d, Some(600))]);
        st.now = d.at(595);
        assert_eq!(st.pill(), Pill::Next(Next { start: d.at(600), title: "Call Ola".into(), join: Some(zoom.into()) }));
        let e = &st.agenda(d)[0];
        assert_eq!((e.title.as_str(), e.link.as_deref()), ("Call Ola", Some(zoom)));
    }
    #[test]
    fn a_holiday_lasts_all_day() {
        let _english = crate::render::english();
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true, link: None }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].start, v[0].end), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
    }
    #[test]
    fn an_appointment_goes_before_music_and_a_timer() {
        let _english = crate::render::english();
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        st.own = vec![OwnEvent::new("Dentist".into(), d, Some(15 * 60))];
        let next = next(d.at(15 * 60), "Dentist");
        st.track = Some(os::media::Track {
            app: String::new(),
            title: "Song".into(),
            artist: String::new(),
            cover: None,
            playing: true,
            position: 0.0,
            duration: 0.0,
            at: Instant::now(),
            can_next: false,
            can_prev: false,
            can_seek: false,
            sources: 1,
        });
        for (minute, shown) in [(30, Pill::Media), (49, Pill::Media), (51, next.clone()), (62, next.clone()), (66, Pill::Media)] {
            st.now = d.at(14 * 60 + minute);
            assert_eq!(st.pill(), shown, "at 14:00 and {minute}");
        }
        st.timer = Some(Timer { total: 60, ends: Instant::now() + std::time::Duration::from_secs(60), paused: None, focus: false });
        for (minute, shown) in [(51, Pill::Timer), (56, next)] {
            st.now = d.at(14 * 60 + minute);
            assert_eq!(st.pill(), shown);
        }
    }
    #[test]
    fn every_event_of_a_day_can_be_reached() {
        let _english = crate::render::english();
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        let event = |h: i64| Event { title: format!("{h}"), place: String::new(), start: d.at(h * 60), end: d.at(h * 60 + 30), all_day: false, link: None };
        st.events = (8..18).map(event).collect();
        (st.day, st.now) = (d, d.at(11 * 60 + 15));
        assert_eq!(st.events_from(), 3, "what is over does not take the room");
        let mut seen: Vec<_> = (3..7).collect();
        for _ in 0..3 {
            st.more_events();
            seen.extend(st.events_from()..st.events_from() + EVENTS);
        }
        seen.sort();
        seen.dedup();
        assert_eq!(seen, (0..10).collect::<Vec<_>>());
        st.events_at = None;
        st.now = d.at(20 * 60);
        assert_eq!(st.events_from(), 6, "the last ones, once all are over");
        st.day = d.add(1);
        assert_eq!(st.events_from(), 0);
        (st.events, st.day) = (vec![event(9)], d);
        st.more_events();
        assert_eq!(st.events_from(), 0);
    }
    #[test]
    fn a_call_waits_in_the_pill_and_lets_others_speak() {
        let mut st = crate::render::demo(true, None, None);
        (st.code, st.toast) = (None, None);
        st.calls = vec![Default::default()];
        assert_eq!(st.pill(), Pill::Call, "before music, a timer and what is next");
        let soon = Instant::now() + Duration::from_secs(5);
        st.toast = Some(Toast { note: st.notes[0].clone(), until: soon, to: To::Sender });
        assert_eq!(st.pill(), Pill::Toast, "a reminder may wait for hours");
        st.toast = None;
        st.volume_until = Some(soon);
        assert_eq!(st.pill(), Pill::Volume);
        st.volume_until = None;
        assert_eq!(st.pill(), Pill::Call);
    }
    #[test]
    fn a_call_can_be_joined_whatever_else_there_is() {
        let _english = crate::render::english();
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let zoom = "https://zoom.us/j/1".to_string();
        let ev = |min: i64, title: &str, link: bool| Event {
            title: title.into(),
            place: String::new(),
            start: TEN + min * 60,
            end: TEN + min * 60 + 1800,
            all_day: false,
            link: link.then(|| zoom.clone()),
        };
        const TEN: i64 = 1_000_000;
        let mut show = |min: i64, events: &[Event], joined: bool| {
            (st.now, st.events) = (TEN + min * 60, events.to_vec());
            st.joined = joined.then(|| (zoom.clone(), TEN - 60));
            st.next_event().map(|n| (n.title, n.join.is_some()))
        };
        let is = |title: &str, join| Some((title.to_string(), join));
        let one = [ev(0, "Standup", true)];
        assert_eq!([-11, -10, 0, 6, 15].map(|m| show(m, &one, false)), [is("Standup", false), is("Standup", true), is("Standup", true), is("Standup", true), is("Standup", true)]);
        assert_eq!(show(16, &one, false), None);
        assert_eq!((show(-1, &one, true), show(6, &one, true)), (is("Standup", true), None), "who is in it needs no button");
        for other in [ev(0, "Focus time", false), ev(-4, "Dentist", false)] {
            assert_eq!(show(0, &[other.clone(), one[0].clone()], false), is("Standup", true));
            assert_eq!(show(0, &[one[0].clone(), other], false), is("Standup", true));
        }
        assert_eq!(show(-20, &[ev(-5, "Lunch", false), one[0].clone()], false), is("Lunch", false));
        assert_eq!(show(9, &[one[0].clone(), ev(15, "Review", true)], false), is("Review", true), "the nearer one");
        // A short one is over before that.
        let short = Event { end: TEN + 420, ..one[0].clone() };
        assert_eq!((show(7, std::slice::from_ref(&short), false), show(8, &[short], false)), (is("Standup", true), None));
        assert_eq!(show(6, &[ev(0, "Lunch", false)], false), None);
    }
    #[test]
    fn the_pill_shows_events_of_your_own() {
        let _english = crate::render::english();
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        let own = |title: &str, start| OwnEvent { title: title.into(), start, midnight: false };
        st.now = d.at(14 * 60 + 30);
        st.own = vec![own("Later", d.at(16 * 60)), own("Dentist", d.at(15 * 60))];
        assert_eq!(st.pill(), next(d.at(15 * 60), "Dentist"));
        st.events = vec![Event { title: "Call".into(), place: String::new(), start: d.at(14 * 60 + 45), end: d.at(15 * 60), all_day: false, link: None }];
        assert_eq!(st.pill(), next(d.at(14 * 60 + 45), "Call"));
        // One without a time is kept at midnight, and does not start then.
        st.now = d.at(23 * 60 + 30);
        st.own = vec![OwnEvent::new("Fireworks".into(), d.add(1), Some(0))];
        st.now = d.at(23 * 60 + 30);
        assert_eq!(st.next_event().map(|e| e.title).as_deref(), Some("Fireworks"), "midnight is a time like any other");
        st.own = vec![own("Birthday", d.add(1).at(0))];
        assert_eq!(st.next_event(), None);
    }
}
