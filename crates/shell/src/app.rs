//! The program: one thread that waits, hears what happened, changes the state and repaints
//! what the change touched. Between events it sleeps.
use crate::icons::FACE;
use crate::jobs::{self, Link, Loader, Msg, StatsAsk};
use crate::kept::{self, Kind};
use crate::overlay::{in_the_middle, Overlay, Panel, Scene, Shown, Side, Slot};
use crate::pictures::{self, Lending};
use crate::state::*;
use crate::surface::{Place, Poke, LEAP};
use crate::update::Answer;
use crate::views::topic;
use crate::win::{self, Call, Ev, Role};
use smooth_compose::{Bitmap, Gfx};
use smooth_core::agents::{Agent, Phase};
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Agents, Config, Devices, DiskShows, Edge, Glass, Hide, Island, MotionSpeed, MotionStyle, Seat, Theme};
use smooth_core::devices::{News as Device, Seen};
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::release::{Memory, News, Version};
use smooth_core::stash::{own_picture, StashKind};
use smooth_core::store::KeptTimer;
use smooth_core::tray_menu::{self, Foreground, MenuFocus};
use smooth_core::usage::{self, Turn};
use smooth_core::{rect, Rect};
use smooth_motion::{Motion, Speed, Style};
use smooth_platform as os;
use smooth_platform::stats::By;
use smooth_platform::{audio, banners, calls, icons, keys, media, net, notify, power, taskbar, tray, util, vault, wins};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Things that happen at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    /// Is what was ended really gone?
    Ended,
    Minute,
    Second,
    Stats,
    /// Something the pill shows has run out.
    Pill,
    Windows,
    /// Is anything covering a screen?
    Look,
    Cover,
    /// The space on the desktop has changed, and its icons go back to their places.
    Icons,
    /// Whether the banner of Windows may still be seen.
    Banner,
    Tip,
    /// The pointer left a preview.
    Unhover,
    /// Something that is dragged rests on an app.
    Through,
    /// Nothing has come of what was started.
    Passing,
    /// Put what was chosen where the user was writing.
    Paste,
    /// The picture of a screenshot reaches the pill.
    Land,
    /// What is being dragged hangs straight again.
    Level,
    /// An island has been held for long enough to be taken.
    Hold,
    Reveal,
    /// Is the window on the pointer still wanted there?
    Haul,
    /// A window that was hidden has its edges back.
    Settle,
    /// Icons of what is being started hop again.
    Hop,
    /// Another profile may be due.
    Profile,
    /// The windows of a layout are coming.
    Bring,
    Switcher,
    Apps,
    Files,
    Towns,
    Rescan,
    Weather,
    Calendars,
    Github,
    Limits,
    Agents,
    /// Is there a new version?
    Update,
    /// What an update has left behind can go.
    Clean,
    Save,
    /// Nobody has looked at the notes for a while, and the locked ones are hidden again.
    Relock,
    /// Something that is kept could not be read at the start.
    Reread,
    Restyle,
    Display,
    Trim,
    /// The second click of a double click on a tray icon did not come.
    TrayClick,
    /// Give a tray app time to take focus or finish exiting.
    TrayMenu,
    /// Is the bar still running?
    Desk,
}

struct TrayMenu {
    window: isize,
    pid: u32,
    input: isize,
    focus: MenuFocus,
}

/// After this many failures the taskbar comes back while we keep trying.
const GIVE_BACK: u32 = 3;
/// How long Explorer may take to arrange the desktop for its new space, in milliseconds.
const SETTLED: u64 = 2000;
/// How long a login code is offered.
const CODE: Duration = Duration::from_secs(45);
/// How often to look for a new version, in milliseconds.
const LOOK: u64 = 6 * 60 * 60_000;

/// What must be written to disk.
#[derive(Default)]
pub struct Unsaved {
    pub config: bool,
    pub todos: bool,
    pub own: bool,
    pub stash: bool,
    pub screen: bool,
    pub stickies: bool,
}
impl Unsaved {
    pub fn any(&self) -> bool {
        self.config || self.todos || self.own || self.stash || self.screen || self.stickies
    }
}

/// Something is being started. Until its window comes, the keyboard stays where it was, and that may be
/// with us. Windows lets the new window have it only sometimes: not after the next key, and that is
/// already the release of Enter; and not if a program hands the work to a copy that is running, as browsers do.
struct Passing {
    /// Who had the keyboard at the start, and who gets it back if nothing comes.
    holder: isize,
    before: isize,
    /// The windows that were open then.
    known: Vec<isize>,
}

pub struct Services {
    pub audio: Sender<audio::Cmd>,
    pub media: Sender<media::Cmd>,
    pub net: Sender<net::Cmd>,
    /// While something needs them.
    pub notes: Option<Sender<notify::Cmd>>,
    pub calls: Sender<calls::Cmd>,
    pub light: Sender<power::Cmd>,
    pub power: Sender<power::Pick>,
    pub stats: Sender<StatsAsk>,
    pub clips: Sender<()>,
    pub looks: Sender<jobs::Looks>,
    pub loader: Loader,
}
impl Services {
    pub fn notes(&self, c: notify::Cmd) {
        if let Some(to) = &self.notes {
            let _ = to.send(c);
        }
    }
}

/// How it was started.
#[derive(Clone, Copy, Default)]
pub struct Run {
    /// Beside the Windows taskbar: no keys taken, nothing hidden.
    pub trial: bool,
    /// Never take the keyboard; for automatic checks.
    pub hands_off: bool,
    /// Only on these screens: the first is bit 0. None of them means whatever the settings say.
    pub screens: u32,
    pub role: Role,
}

pub struct App {
    pub gfx: Rc<Gfx>,
    pub st: State,
    pub motion: Motion,
    pub run: Run,
    pub link: Link,
    rx: Receiver<Msg>,
    host: isize,
    pub to: Services,
    pub screens: Vec<Overlay>,
    pub shown: Shown,
    pub dirty: u32,
    timers: Vec<(Tick, Instant)>,
    pub unsaved: Unsaved,
    ledger: kept::Ledger,
    pub lister: wins::Lister,
    walls: HashMap<isize, Rc<Bitmap>>,
    /// How full each limit was at the last look: account, limit, length.
    used_up: HashMap<(String, String, i64), f32>,
    /// When T3 Code last wrote something.
    agents_at: Option<(u64, std::time::SystemTime)>,
    // The pointer and the keyboard.
    pub hover: Option<(isize, Slot, Option<Place>)>,
    /// Where it is, on which input window.
    pub pointer: Option<(isize, f32, f32)>,
    /// Where the last event had it, on the desktop.
    pub last: (i32, i32),
    /// Cursor position when the switcher opened; hover selection waits until it moves.
    pub switch_cursor: Option<(i32, i32)>,
    /// Parts of a wheel step not used yet.
    pub turned: i32,
    pub grab: crate::input::Grab,
    pub hold: Option<crate::input::Hold>,
    pub lifted: Option<crate::input::Lifted>,
    pub focus_tray: bool,
    pub focus: Option<(isize, Slot, Place)>,
    /// What the place with the focus is called.
    pub focus_name: String,
    /// And what it does, which tells one thing in a list from the next.
    pub focus_act: Act,
    /// The user has pressed it.
    pub focus_used: bool,
    /// The last click that removed something, and where.
    pub removed: Option<(Instant, i32, i32)>,
    /// A window that was put somewhere while its edges could not be seen: where on which screen.
    pub settling: Option<(isize, isize, smooth_core::Rect)>,
    /// Processes that could not be ended, and what they are called. Some of them end by themselves a moment later.
    pub ending: Vec<(u32, String)>,
    /// What was done to the text of many lines that is being written.
    pub typing: Option<(Field, smooth_core::undo::Undo<crate::input::Typed>)>,
    /// The last press on a picture with words in it, where, and how many came that soon.
    pub pressed_word: Option<(Instant, (f32, f32), u32)>,
    /// How many pictures were opened to choose from.
    pub reads: u64,
    /// Of the bar, when room was made for it.
    rows: usize,
    /// The last key pressed what has the focus, so the letter it makes is not for the field.
    pub key_used: bool,
    /// The panel was opened by pointing, so it leaves with the pointer and never takes the keyboard.
    pub soft: bool,
    /// Whose keyboard it was before a panel took it.
    pub before: isize,
    pub active: bool,
    tray_menu: Option<TrayMenu>,
    passing: Option<Passing>,
    // The world outside.
    /// Screens covered by something that is full screen, and those where a window reaches the bar.
    pub covered: Vec<isize>,
    reached: Vec<isize>,
    /// The screen where the pointer called the bar back.
    pub revealed: Option<isize>,
    pub game: bool,
    visible: bool,
    /// The player whose sound moves the bars.
    listening: Option<String>,
    used: (String, i64),
    /// The last notification shown, and when.
    said: (String, Instant),
    devices: smooth_core::devices::Watch,
    devices_at: Option<Instant>,
    /// How many times in a row the screens could not be set up.
    failed: u32,
    pub tray_click: Option<(usize, Instant)>,
    /// Apps being started, how many windows each had before, and how many hops are left.
    starting: Vec<(String, usize, u32)>,
    /// The layout that is coming back.
    pub bringing: Option<crate::spaces::Bringing>,
    /// The virtual desktop that was asked for last, and when.
    pub going: Option<(usize, Instant)>,
    pub switch_all: Vec<isize>,
    // What was copied; see `clips`.
    pub pasting: Option<crate::clips::Pasting>,
    pub flight: Option<crate::clips::Flight>,
    pub shots: smooth_core::stash::ShotOffers,
    /// What Windows shows the volume in, and whether the pill does it instead.
    bubble: (isize, smooth_core::bubble::Bubble),
    banner: smooth_core::banner::Banner,
    /// What something from another program is dragged over, and where that is.
    pub through: (smooth_core::through::Through, Option<(isize, Rect)>),
    /// The pill speaks for the banner of Windows.
    speaks: bool,
    /// The last call that was answered. For a moment Windows still lists it.
    answered: Option<(String, Instant)>,
    /// The last version of a screenshot that is being drawn on.
    pub sketch: Option<u64>,
    /// What was said already about copies that are too large.
    pub too_much: smooth_core::stash::Told,
    /// The snippet is to be saved as soon as all of its looks are there.
    pub save_soon: bool,
    /// What is being dragged into another program.
    pub taking: Option<crate::clips::Taking>,
    /// Bring what is selected into view after the next painting.
    pub reveal: bool,
    /// What the bar and the sticky notes know about their alarms.
    pub alarms: crate::notes::Alarms,
    apps_at: Option<Instant>,
    /// How long to wait before each further look at them, the next one last.
    apps_again: Vec<u64>,
    /// About updates, from one run to the next.
    memory: Memory,
    /// Labels of what is there and could not be read so far.
    pub unread: Vec<&'static str>,
    /// The user knows that something is not saved.
    told: bool,
    /// When this copy began.
    pub began: std::time::SystemTime,
    pub lending: Lending,
    /// The pins the order of the apps was made for.
    pins_were: Vec<String>,
    quit: bool,
    /// Start again after that.
    again: bool,
    // For a copy that is not the bar; see `desk`.
    pub left: smooth_core::store::Left,
    /// The process of the bar, and whether it runs beside the taskbar.
    pub shell: Option<(u32, bool)>,
    /// What is full screen above the widget.
    pub over: Option<isize>,
    /// When the lists counted in the manager were written.
    pub counted: Vec<Option<std::time::SystemTime>>,
    /// Somebody is at the floating clipboard, so nothing in it moves away from under the pointer; and whether what was used had been
    /// searched for.
    pub still: bool,
    pub found: bool,
    /// Smooth ends because somebody wants it to, and not to come back.
    pub for_good: bool,
    /// Something full screen the user wants the floating clipboard above, and since when it is asked for.
    pub above: (isize, Option<Instant>),
    /// These were switched on here, and start as soon as that is written down.
    due: Vec<Role>,
}

/// What is kept, or the default. If it is there and cannot be read, its label is written down: it is read again later, and
/// not replaced before that.
fn read<T: Default>(from: std::io::Result<T>, label: &'static str, unread: &mut Vec<&'static str>) -> T {
    from.unwrap_or_else(|_| {
        unread.push(label);
        T::default()
    })
}

fn power_source_changed(before: Option<power::Battery>, after: Option<power::Battery>) -> bool {
    before.map(|b| (b.plugged, b.saver)) != after.map(|b| (b.plugged, b.saver))
}

/// Which app each of these windows belongs to.
pub fn owners(st: &State, list: &[wins::Win]) -> HashMap<isize, String> {
    let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
    let mut owner = HashMap::new();
    for w in list {
        let own = smooth_core::tasks::own_shortcut(&w.aumid, &st.shortcuts, &apps).map(str::to_string);
        let app = || smooth_core::tasks::match_app(&w.aumid, &w.exe, &apps).map(|i| st.apps[i].id.clone());
        let id = own.or_else(app).unwrap_or_else(|| {
            // A pinned program that is not in the app list goes by its path.
            if !w.exe.is_empty() {
                w.exe.clone()
            } else {
                w.aumid.clone()
            }
        });
        owner.insert(w.hwnd, id);
    }
    owner
}

impl App {
    pub fn new(run: Run, pane: usize) -> Result<App> {
        let desk = run.role.desk();
        let (v, mut unread) = (vault::own(), vec![]);
        let cfg = kept::settings_at_start().unwrap_or_else(|_| {
            unread.push(kept::SETTINGS);
            smooth_core::config::Config::default().careful()
        });
        let ledger = kept::Ledger::new(cfg.clone());
        let look = util::system_look();
        win::register(run.role)?;
        let host = win::host(run.role)?;
        let (link, rx) = Link::new(host);
        let gfx = Gfx::new()?;
        gfx.shared.set_family(&cfg.look.font);
        let mut st = State::new(cfg, look);
        st.user = util::user_name();
        if !desk {
            st.todos = read(v.load(kept::TODOS), kept::TODOS, &mut unread);
            st.own = read(v.load(kept::EVENTS), kept::EVENTS, &mut unread);
            st.stash = read(v.load(kept::STASH), kept::STASH, &mut unread);
            st.screen = read(v.load(kept::SCREEN), kept::SCREEN, &mut unread);
        }
        if run.role != Role::Manager && run.role != Role::Widget && run.role != Role::Clock && run.role != Role::Board {
            st.stickies = read(kept::stickies(v).map(Option::unwrap_or_default), kept::STICKIES, &mut unread);
        }
        st.desk.slip = if let Role::Slip(id) = run.role { Some(id) } else { None };
        let known = st.stickies.clone();
        st.battery = power::battery();
        st.claude_ready = crate::install::claude_ready();
        st.autostart = crate::install::autostart();
        // Whoever only manages needs none of these. Nobody listens at the other end, and that is fine with them.
        let to = if desk {
            Services {
                audio: channel().0,
                media: channel().0,
                net: channel().0,
                notes: None,
                calls: channel().0,
                light: channel().0,
                power: channel().0,
                stats: jobs::stats(&link),
                clips: channel().0,
                looks: channel().0,
                loader: Loader::new(&link),
            }
        } else {
            Services {
                audio: audio::start(link.post(Msg::Sound)),
                media: media::start(link.post(Msg::Track), link.post(Msg::Players)),
                net: net::start(link.post(Msg::Net)),
                notes: st.cfg.reads_notifications().then(|| notify::start(link.post(Msg::Notes))),
                calls: calls::start(link.post(Msg::Calls)),
                light: power::brightness(link.post(Msg::Screens)),
                power: power::schemes(link.post(Msg::Schemes)),
                stats: jobs::stats(&link),
                clips: jobs::clips(&link),
                looks: channel().0,
                loader: Loader::new(&link),
            }
        };
        let mut a = App {
            gfx,
            st,
            motion: Motion::default(),
            run,
            link,
            rx,
            host,
            to,
            screens: vec![],
            shown: Shown::default(),
            dirty: topic::ALL,
            timers: vec![],
            unsaved: Unsaved::default(),
            ledger,
            lister: wins::Lister::default(),
            walls: HashMap::new(),
            used_up: HashMap::new(),
            agents_at: None,
            hover: None,
            pointer: None,
            last: (0, 0),
            switch_cursor: None,
            key_used: false,
            turned: 0,
            grab: crate::input::Grab::None,
            hold: None,
            lifted: None,
            focus_tray: false,
            focus: None,
            focus_name: String::new(),
            focus_act: Act::None,
            focus_used: false,
            removed: None,
            settling: None,
            ending: vec![],
            typing: None,
            pressed_word: None,
            reads: 0,
            rows: 1,
            soft: false,
            before: 0,
            passing: None,
            active: false,
            tray_menu: None,
            covered: vec![],
            reached: vec![],
            revealed: None,
            game: false,
            visible: true,
            listening: None,
            used: (String::new(), util::now()),
            said: (String::new(), Instant::now()),
            devices: Default::default(),
            devices_at: None,
            failed: 0,
            tray_click: None,
            starting: vec![],
            bringing: None,
            going: None,
            switch_all: vec![],
            pasting: None,
            flight: None,
            shots: Default::default(),
            bubble: Default::default(),
            banner: Default::default(),
            through: Default::default(),
            speaks: false,
            answered: None,
            sketch: None,
            too_much: Default::default(),
            save_soon: false,
            taking: None,
            reveal: false,
            alarms: crate::notes::Alarms::new(known),
            apps_at: None,
            apps_again: vec![],
            memory: v.load(kept::UPDATE).unwrap_or_default(),
            unread,
            told: false,
            began: std::time::SystemTime::now(),
            lending: Lending::new(pictures::lent_by(v, run.role)),
            pins_were: vec![],
            quit: false,
            again: false,
            left: Default::default(),
            shell: None,
            over: None,
            counted: vec![],
            still: false,
            found: false,
            for_good: false,
            above: (0, None),
            due: vec![],
        };
        if desk {
            a.furnish(pane)?;
            return Ok(a);
        }
        if run.trial {
            win::mark_trial(host);
        }
        a.tidy();
        let left = a.lending.leftovers(v, a.st.stash.items.iter().filter_map(|i| i.face()).filter(|p| own_picture(p)));
        a.redrawn(left);
        a.left_by_board();
        if a.st.stash.forget_codes() {
            a.unsaved.stash = true;
            a.after(Tick::Save, 1000);
        }
        a.look();
        a.windows();
        a.build()?;
        // take_over reserves space after asking Explorer to hide its bar. Reserving it
        // in build would queue a strip helper per screen ahead of that request.
        a.take_over();
        // Everything else arrives while the bar is already there.
        wins::watch(a.link.post(Msg::Windows));
        os::privacy::watch(a.link.post(Msg::InUse));
        os::desktops::watch(a.link.post(Msg::Desktops));
        os::apps::watch(a.link.post(|()| Msg::AppsChanged));
        a.refresh_apps();
        a.wallpaper();
        a.power();
        let now = Instant::now();
        for t in [Tick::Minute, Tick::Weather, Tick::Calendars, Tick::Github, Tick::Limits, Tick::Agents, Tick::Look] {
            a.at(t, now);
        }
        a.arrived();
        for r in Role::COMPANIONS {
            a.start_beside(r, false);
        }
        if !a.unread.is_empty() {
            a.say(tr("Some of your data cannot be read right now"), tr("Smooth tries again and leaves it alone until then"));
            a.after(Tick::Reread, 5000);
        }
        a.tell_mended();
        if a.unread.contains(&kept::SETTINGS) {
            // Not a first start, only one that knows nothing yet.
            return Ok(a);
        }
        if !a.st.cfg.general.welcomed && !run.hands_off {
            a.open(What::Welcome(0), None, None);
        }
        Ok(a)
    }

    // Time.

    /// Do this at `when`; an earlier appointment is kept.
    pub fn at(&mut self, t: Tick, when: Instant) {
        match self.timers.iter_mut().find(|x| x.0 == t) {
            Some(x) => x.1 = x.1.min(when),
            None => self.timers.push((t, when)),
        }
    }
    pub fn after(&mut self, t: Tick, ms: u64) {
        self.at(t, Instant::now() + Duration::from_millis(ms));
    }
    /// Do this `ms` from now, however often it was asked for before.
    pub fn later(&mut self, t: Tick, ms: u64) {
        self.cancel(t);
        self.after(t, ms);
    }
    pub fn cancel(&mut self, t: Tick) {
        self.timers.retain(|x| x.0 != t);
    }
    pub fn waiting(&self, t: Tick) -> bool {
        self.timers.iter().any(|x| x.0 == t)
    }

    pub fn main_loop(&mut self) {
        while !self.quit {
            let next = self.settle();
            // The compositor sends what was changed from inside `GetMessageW`. Waiting in any
            // other way, however similar, leaves its changes lying around until something else happens.
            unsafe {
                let mut m = MSG::default();
                let due = next.is_some_and(|t| t <= Instant::now());
                if !due {
                    let ms = next.map_or(60_000, |t| t.saturating_duration_since(Instant::now()).as_millis().min(60_000) as u32 + 1);
                    SetTimer(Some(util::hwnd(self.host)), 1, ms, None);
                    if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                        self.quit = true;
                    }
                    // Without this the key that wakes us up types nothing.
                    let _ = TranslateMessage(&m);
                    win::dispatch(&m, self.live());
                }
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.message == WM_QUIT {
                        self.quit = true;
                    }
                    let _ = TranslateMessage(&m);
                    win::dispatch(&m, self.live());
                }
            }
            while let Some(e) = win::next() {
                self.event(e);
            }
            self.link.awake();
            while let Ok(m) = self.rx.try_recv() {
                self.message(m);
            }
            let now = Instant::now();
            let due: Vec<Tick> = self.timers.iter().filter(|t| t.1 <= now).map(|t| t.0).collect();
            for t in due {
                self.cancel(t);
                self.tick(t);
            }
        }
        self.leave();
    }

    /// How to paint while Windows has the loop.
    fn live(&mut self) -> win::Live {
        /// # Safety
        /// `app` is the one that is handing over a message right now, and does nothing else until that is done.
        unsafe fn paint(app: *mut std::ffi::c_void) {
            let a = unsafe { &mut *app.cast::<App>() };
            while let Some(e) = win::next() {
                a.event(e);
            }
            a.settle();
        }
        ((self as *mut App).cast(), paint)
    }

    /// Repaint what changed and find out when something happens next.
    pub fn settle(&mut self) -> Option<Instant> {
        if self.dirty & (topic::VIEW | topic::EDIT | topic::UPDATE) != 0 {
            match self.panel() {
                Some(What::Gadget) => (self.st.desk.tall, self.st.desk.notice_tall) = crate::views::gadget::measure(&self.gfx, &self.st),
                Some(What::Board) => self.st.desk.notice_tall = crate::views::board::measure(&self.gfx, &self.st),
                Some(What::Stickies) => self.st.desk.notice_tall = crate::views::stickies::measure(&self.gfx, &self.st),
                _ => {}
            }
        }
        if self.dirty & !(topic::EDIT | topic::ICONS) != 0 {
            if let Some(mut m) = self.st.model.take() {
                crate::render::renew(&mut m, &self.st);
                self.st.model = Some(m);
            }
        }
        if self.dirty != 0 {
            self.aside();
            let dirty = std::mem::take(&mut self.dirty);
            self.refresh(dirty);
        }
        let now = Instant::now();
        let mut next = None::<Instant>;
        for s in &mut self.screens {
            if let Some(t) = s.tick(now) {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        }
        self.timers.iter().map(|t| t.1).chain(next).min()
    }

    /// The bar has more rows now, or fewer. While an island is only held over another one, no window moves.
    fn keep_rows_clear(&mut self) {
        let rows = self.st.cfg.bar.rows();
        if self.shown.held.is_none() && std::mem::replace(&mut self.rows, rows) != rows {
            self.reserve();
        }
    }
    fn refresh(&mut self, dirty: u32) {
        self.keep_rows_clear();
        self.st.arranging = match self.panel() {
            Some(What::Customize | What::Arrange) => true,
            // Apps can be moved between these and the bar, so it goes on.
            Some(What::Folder(_) | What::Widget(Island::Apps)) => self.st.arranging,
            _ => false,
        };
        self.st.watch_arranging(matches!(self.grab, crate::input::Grab::None));
        let mut failed = false;
        for s in &mut self.screens {
            failed |= s.refresh(&self.st, self.motion, &self.shown, dirty).is_err();
        }
        // The graphics device can be taken away at any time: a driver update, a crash, sleep.
        if failed && self.gfx.recover() {
            for s in &mut self.screens {
                s.recover_thumbs();
            }
            self.restyle();
            for s in &mut self.screens {
                let _ = s.refresh(&self.st, self.motion, &self.shown, topic::ALL);
            }
        }
        let wanted: Vec<String> = self.st.wanted.borrow_mut().drain().collect();
        for id in self.st.asked.take() {
            self.look_up(jobs::Looks::Glance(id));
        }
        self.take_off();
        if std::mem::take(&mut self.reveal) {
            if let Some((n, slot)) = self.front() {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
                    let what = s.what.clone();
                    s.page.reveal(cx, &what)
                });
            }
        }
        if !wanted.is_empty() {
            self.thin_out();
        }
        for k in wanted {
            // Remember that it is on its way, or it would be asked for with every repaint.
            if self.st.icons.borrow_mut().insert(k.clone(), None).is_none() {
                let window = self.st.tasks.iter().find(|t| t.id == k).and_then(|t| t.windows.first().copied());
                self.to.loader.load(k, window);
            }
        }
        self.check_focus();
        self.demand();
        crate::uia::publish(self);
    }

    /// Start and stop whatever costs something, depending on what is on show.
    fn demand(&mut self) {
        if self.desk() {
            let d = &self.st.desk;
            let shows = d.running && !d.no_picture && matches!(self.panel(), Some(What::Manager(p)) if crate::views::manager::pictured(*p));
            if shows && !self.waiting(Tick::Stats) {
                self.after(Tick::Stats, if self.st.cpu.len() < 2 { 250 } else { 4000 });
            } else if !shows {
                self.cancel(Tick::Stats);
            }
            return;
        }
        let bar = self.visible && !self.game && self.screens.iter().any(|s| s.side == Side::Here);
        let widget = match self.shown.panel.as_ref().map(|p| &p.what) {
            Some(What::Widget(i)) => Some(*i),
            _ => None,
        };
        let measured = |i: &Island| matches!(i, Island::Memory | Island::Cpu | Island::Gpu | Island::Disk | Island::Network);
        let stats = widget.is_some_and(|i| measured(&i)) || bar && self.st.cfg.bar.order.iter().any(measured);
        if stats && !self.waiting(Tick::Stats) {
            // Real numbers as soon as possible: the processor's load needs two looks.
            self.after(
                Tick::Stats,
                if self.st.cpu.len() < 2 {
                    250
                } else if widget.is_some() {
                    1000
                } else {
                    2000
                },
            );
        } else if !stats {
            self.cancel(Tick::Stats);
        }
        // The second hand: a running timer, or a song that is being looked at.
        let home = self.shown.panel.as_ref().is_some_and(|p| p.what == What::Home);
        let playing = self.st.track.as_ref().is_some_and(|t| t.playing);
        let running = self.st.timer.as_ref().filter(|t| t.paused.is_none()).map(|t| t.left());
        if let Some(left) = running {
            let ms = left.subsec_millis() as u64 + 2;
            self.after(Tick::Second, if ms > 990 || left.is_zero() { 1 } else { ms });
        } else if home && playing {
            self.after(Tick::Second, 1000);
        }
        // When does what the pill shows run out?
        let now = Instant::now();
        let ends = [self.st.volume_until, self.st.toast.as_ref().map(|t| t.until), self.st.code.as_ref().map(|c| c.until), self.st.shot.map(|s| s.until)];
        if let Some(t) = ends.into_iter().flatten().filter(|t| *t > now).min() {
            self.cancel(Tick::Pill);
            self.at(Tick::Pill, t);
        }
        let dance = self.visible && !self.game && playing && !self.motion.reduced && self.screens.iter().any(|s| s.has_wave());
        let player = self.st.track.as_ref().filter(|_| dance).map(|t| t.app.clone());
        if player != self.listening {
            self.listening = player.clone();
            if let Some(app) = player {
                audio::listen(app, self.link.post(Msg::Levels));
            } else {
                audio::stop_listening();
                self.st.levels = [0.0; os::audio::BANDS];
                let time = if self.motion.reduced { Duration::from_millis(1) } else { Duration::from_millis(250) };
                for s in &self.screens {
                    s.levels(&[0.0; 5], time);
                }
            }
        }
    }

    fn tick(&mut self, t: Tick) {
        // These are for the bar, which sees to them itself.
        if self.desk() && matches!(t, Tick::Weather | Tick::Calendars | Tick::Github | Tick::Agents | Tick::Clean | Tick::Look | Tick::Cover | Tick::Icons) {
            return;
        }
        match t {
            Tick::Desk => self.look_at_shell(),
            Tick::Minute if self.desk() => {
                self.st.now = util::local_now();
                self.dirty |= topic::CLOCK;
                self.power();
                self.windows();
                if self.run.role == Role::Board {
                    self.look_after_lent(false);
                }
                if self.run.role.notes() {
                    self.minute_of_notes();
                }
                self.after(Tick::Minute, (60 - self.st.now.rem_euclid(60)) as u64 * 1000 + 20);
            }
            Tick::Stats if self.desk() => {
                let _ = self.to.stats.send(StatsAsk { disks: true, disk_activity: false, gpu: self.st.cfg.bar.order.contains(&Island::Gpu), top: None });
            }
            Tick::Minute => {
                self.st.now = util::local_now();
                self.dirty |= topic::CLOCK | topic::AGENDA;
                self.power();
                self.screen_time();
                self.ask_devices();
                self.ring_notes(true);
                self.morning();
                self.look_after_lent(false);
                self.left_by_board();
                self.after(Tick::Profile, 0);
                self.after(Tick::Minute, (60 - self.st.now.rem_euclid(60)) as u64 * 1000 + 20);
            }
            Tick::Second if self.run.role == win::Role::Clock => self.clock_ticks(),
            Tick::Second => {
                if self.st.timer.as_ref().is_some_and(|t| t.paused.is_none() && t.left().is_zero()) {
                    self.timer_done();
                }
                self.dirty |= topic::TIMER | if self.shown.panel.as_ref().is_some_and(|p| p.what == What::Home) { topic::MEDIA } else { 0 };
            }
            Tick::Stats => {
                let widget = match self.shown.panel.as_ref().map(|p| &p.what) {
                    Some(What::Widget(i)) => Some(*i),
                    _ => None,
                };
                let bar = self.visible && !self.game && self.screens.iter().any(|s| s.side == Side::Here);
                let disk_bar = bar && self.st.cfg.bar.order.contains(&Island::Disk);
                let ask = StatsAsk {
                    disks: widget == Some(Island::Disk) || disk_bar,
                    disk_activity: widget == Some(Island::Disk) || disk_bar && self.st.cfg.bar.disk == DiskShows::Activity,
                    gpu: widget == Some(Island::Gpu) || bar && self.st.cfg.bar.order.contains(&Island::Gpu),
                    top: match widget {
                        Some(Island::Memory) => Some(By::Memory),
                        Some(Island::Cpu) => Some(By::Cpu),
                        Some(Island::Gpu) => Some(By::Gpu),
                        Some(Island::Network) if self.st.net_shares => Some(By::Network),
                        _ => None,
                    },
                };
                let _ = self.to.stats.send(ask);
            }
            Tick::Pill => {
                let now = Instant::now();
                if self.st.toast.as_ref().is_some_and(|t| t.until <= now) {
                    self.st.toast = None;
                }
                if self.st.code.as_ref().is_some_and(|c| c.until <= now) {
                    self.st.code = None;
                    if self.soft && self.panel() == Some(&What::Code) {
                        self.close(false);
                    }
                }
                self.shot_expires();
                self.dirty |= topic::PILL | topic::NOTES;
            }
            Tick::Paste => self.go_on_pasting(),
            Tick::Land => self.land(),
            Tick::Level => self.level(),
            Tick::Windows => {
                self.windows();
                self.look_around();
            }
            Tick::Passing => {
                if let Some(p) = self.passing.take() {
                    let ours = self.screens.iter().any(|s| s.input == p.holder);
                    if ours && wins::foreground() == p.holder && self.shown.panel.is_none() && wins::exists(p.before) {
                        wins::activate(p.before);
                    }
                }
            }
            Tick::Hold => self.held_on(),
            Tick::Haul if matches!(self.grab, crate::input::Grab::Tray(_)) => self.drag_tray(),
            Tick::Haul if matches!(self.grab, crate::input::Grab::Words(_)) => self.pull_words(),
            Tick::Haul if matches!(self.grab, crate::input::Grab::Loose(_)) => self.drag_loose(),
            Tick::Haul => self.haul(),
            Tick::Settle => self.set_edges(),
            Tick::Look => {
                self.keep_taskbar();
                self.look_around();
                self.after(Tick::Look, 2000);
            }
            Tick::Cover => {
                taskbar::cover_again();
                self.later(Tick::Icons, SETTLED);
            }
            Tick::Icons => icons::settle(),
            Tick::Banner => {
                self.one_voice();
                if !self.st.calls.is_empty() {
                    // Somebody may answer it elsewhere, and Windows does not say so while there are others.
                    let _ = self.to.calls.send(calls::Cmd::Look);
                    self.after(Tick::Banner, 3000);
                }
            }
            Tick::Tip => self.show_tip(),
            Tick::Unhover => {
                if self.soft {
                    self.close(false);
                }
            }
            Tick::Through => self.pass_through(),
            Tick::Reveal => {
                if let Some(s) = self.screens.iter().find(|s| s.side != Side::Here && !self.covered.contains(&s.m.id) && self.at_edge(s)) {
                    self.revealed = Some(s.m.id);
                    self.look_around();
                }
            }
            Tick::Hop => self.hop(),
            Tick::Profile => self.follow_profile(),
            Tick::Bring => self.bring(),
            Tick::Switcher => self.open_switcher(),
            Tick::Apps => {
                self.apps_at = None;
                self.refresh_apps();
                if let Some(ms) = self.apps_again.pop() {
                    self.after(Tick::Apps, ms);
                }
            }
            Tick::Files => {
                let q = self.st.draft(Field::Search).trim().to_string();
                if self.st.cfg.search.files && q.chars().count() >= 2 {
                    jobs::files(&self.link, q, self.st.cfg.search.finder);
                }
            }
            Tick::Ended => {
                let mut left: Vec<String> = std::mem::take(&mut self.ending).into_iter().filter(|e| wins::alive(e.0)).map(|e| e.1).collect();
                left.dedup();
                for name in left {
                    self.say(tr("Windows did not allow it"), &name);
                }
            }
            Tick::Towns => {
                // A city that is in the list needs nobody to ask.
                let f = if self.st.field == Some(Field::City) { Field::City } else { Field::Town };
                let q = self.st.draft(f).trim().to_string();
                if q.chars().count() >= 2 && (f == Field::Town || smooth_core::cities::find(&q).is_empty()) {
                    jobs::towns(&self.link, &q);
                }
            }
            Tick::Rescan => {
                let cmd = match self.panel() {
                    Some(What::Quick(Quick::Wifi)) => net::Cmd::Scan,
                    Some(What::Quick(Quick::Bluetooth)) => net::Cmd::Devices,
                    _ => return,
                };
                let _ = self.to.net.send(cmd);
                self.after(Tick::Rescan, 10_000);
            }
            Tick::Weather => {
                if let Some(t) = &self.st.cfg.weather.town {
                    jobs::weather(&self.link, t);
                    self.after(Tick::Weather, 30 * 60_000);
                }
            }
            Tick::Calendars => {
                let urls = self.st.cfg.feeds.calendars.clone();
                if !urls.is_empty() {
                    jobs::calendars(&self.link, urls);
                    self.after(Tick::Calendars, 30 * 60_000);
                }
            }
            Tick::Github => {
                if !self.st.cfg.feeds.github.is_empty() {
                    jobs::github(&self.link, &self.st.cfg.feeds.github);
                    self.after(Tick::Github, 60 * 60_000);
                }
            }
            Tick::Limits => {
                jobs::limits(&self.link, &self.st.cfg.ai);
                self.after(Tick::Limits, if self.st.cfg.bar.order.contains(&Island::Ai) { 60_000 } else { 600_000 });
            }
            Tick::Agents if self.st.cfg.alerts.agents != Agents::Off => {
                let now = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::stamp(&r));
                if now != self.agents_at {
                    self.agents_at = now;
                    jobs::agents(&self.link);
                }
                self.after(Tick::Agents, 2000);
            }
            Tick::Agents => {
                (self.agents_at, self.st.agents) = (None, None);
                self.dirty |= topic::APPS | topic::PILL;
            }
            Tick::Update => {
                if self.st.cfg.general.updates && !self.st.update.busy() {
                    crate::update::look(&self.link);
                    self.after(Tick::Update, LOOK);
                }
            }
            Tick::Clean if self.st.update.busy() => {}
            Tick::Clean => {
                crate::update::clean();
                self.move_in();
            }
            Tick::Relock => self.hide_locked(),
            Tick::Save => self.save(),
            Tick::Reread => self.read_again(),
            Tick::Restyle => self.restyle(),
            Tick::Display => self.rebuild(),
            Tick::Trim => {
                if self.shown.panel.is_none() {
                    self.thin_out();
                    self.gfx.trim();
                    util::give_back();
                }
            }
            Tick::TrayClick => {
                self.tray_click = None;
                let ours = self.screens.iter().any(|s| s.input == wins::foreground());
                if !ours && !self.soft && self.tray_menu.is_none() && self.panel().is_some_and(|p| matches!(p, What::Quick(_))) {
                    self.close(false);
                }
            }
            Tick::TrayMenu => self.tray_foreground(true),
        }
    }

    // What the system says.

    fn event(&mut self, e: Ev) {
        match e {
            Ev::Active(h, on) => {
                if !self.screens.iter().any(|s| s.input == h) {
                    return;
                }
                self.active = on;
                if on && self.st.startup.is_some() {
                    // Somebody may have been in Task Manager.
                    self.look_at_startup();
                }
                if on && self.st.debloat.is_some() {
                    self.look_at_debloat();
                }
                if on {
                    self.look_at_finder();
                }
                if self.tray_menu.is_some() {
                    self.tray_foreground(false);
                    return;
                }
                // The first click on an icon may bring its program forward; the second one still needs the icon.
                if !on && self.tray_click.is_some() {
                    return;
                }
                // Clicking anywhere else closes what is open. If it is on another screen, the keyboard has only gone there.
                let here = |p: &Option<Panel>| p.as_ref().is_some_and(|p| self.screen(p.monitor).is_none_or(|s| s.input == h));
                // What is in the middle of the screen is a window of its own, and stays next to the others.
                if !on && !self.soft && here(&self.shown.panel) && !self.panel().is_some_and(in_the_middle) {
                    self.close(false);
                } else if !on {
                    if here(&self.shown.menu) {
                        self.close_menu();
                    }
                    if matches!(self.panel(), Some(What::Settings(_) | What::Welcome(_) | What::Manager(_) | What::Gadget | What::Board | What::Stickies)) {
                        // What is typed now goes elsewhere.
                        self.set_field(None);
                    }
                }
                self.choosing();
            }
            Ev::Shell(code, h) => self.shell(code, h),
            Ev::Clipboard => {
                if self.st.cfg.feeds.clipboard {
                    // That thread is gone? The next one takes over, and nothing is lost.
                    if self.to.clips.send(()).is_err() {
                        self.to.clips = jobs::clips(&self.link);
                        let _ = self.to.clips.send(());
                    }
                }
            }
            Ev::Settings(what) => {
                // SPI_SETDESKWALLPAPER
                if what == 0x14 {
                    self.wallpaper();
                }
                let look = util::system_look();
                if look != self.st.look {
                    self.st.look = look;
                    self.look();
                    self.restyle();
                    self.wallpaper();
                }
                self.after(Tick::Display, 400);
            }
            Ev::Display => {
                icons::forget();
                self.after(Tick::Display, 400);
            }
            Ev::Resumed => {
                self.after(Tick::Display, 800);
                self.after(Tick::Minute, 0);
                for t in [Tick::Weather, Tick::Calendars, Tick::Github] {
                    self.later(t, 8000);
                }
                let _ = self.to.net.send(net::Cmd::Refresh);
                self.power();
                self.refresh_power();
            }
            Ev::Visible(on) if self.desk() => {
                if !on {
                    self.hide_locked();
                }
            }
            Ev::Visible(on) => {
                self.screen_time();
                self.visible = on;
                self.dirty |= topic::CLOCK;
            }
            Ev::Power => {
                if self.power() {
                    self.refresh_power();
                }
            }
            Ev::Explorer if self.desk() => {}
            Ev::Sized(_) | Ev::Close(_) => self.desk_event(e),
            Ev::Explorer => {
                // A new taskbar knows nothing about the old one, nor about our strips.
                icons::forget();
                if !self.run.trial {
                    taskbar::cover_again();
                }
                for s in &mut self.screens {
                    s.forget_strip();
                }
                self.reserve();
                self.after(Tick::Cover, 1500);
            }
            Ev::Strip => {
                if self.shown.held.is_none() {
                    self.screens.iter_mut().for_each(|s| s.check_strip(&self.st));
                }
            }
            Ev::Ending => {
                self.screen_time();
                self.save();
            }
            Ev::Call(c, more) if self.desk() => self.desk_called(c, more),
            Ev::Call(c, more) => self.called(c, more),
            Ev::Drop(h, files, text) => self.dropped(h, files, text),
            Ev::Drag(h, at, good) => self.dragged(h, at, good),
            Ev::Ask(h, n, act, a) => self.asked(h, n, act, a),
            e => self.input(e),
        }
    }

    /// Another copy asks for something.
    fn called(&mut self, c: Call, more: usize) {
        let forget = |a: &mut App, k| {
            a.clear(k);
            win::answer(more);
        };
        match c {
            Call::Show => self.open(What::Settings(Page::General), None, None),
            // With a 1 it makes room for another version.
            Call::Quit => {
                self.for_good = more == 0;
                self.quit();
            }
            Call::Restart => self.start_again(),
            Call::Reload => self.reload(),
            Call::Tray => self.open(What::Quick(Quick::Tray), None, None),
            Call::Customize => self.open(What::Customize, None, None),
            Call::PinClip | Call::DropClip | Call::UseClip => self.board_asks(c, more),
            // It has only just begun, and knows what is on the disk.
            Call::Clips => self.tell_board(),
            Call::WordsRead | Call::NoteShow | Call::Gather => {}
            Call::Notes => self.ring_notes(false),
            Call::ClearClips => forget(self, Kind::Clips),
            Call::ClearLists => forget(self, Kind::Lists),
            Call::ClearScreen => forget(self, Kind::Screen),
            Call::ClearAll => forget(self, Kind::All),
        }
    }
    pub fn start_again(&mut self) {
        self.again = true;
        self.quit();
    }
    /// Somebody else has written the settings.
    pub fn reload(&mut self) {
        if let Ok(c) = self.ledger.pull(vault::own(), &self.st.cfg) {
            self.adopt(c);
        }
        self.tell_mended();
    }
    /// The settings were damaged, and something else is in their place.
    fn tell_mended(&mut self) {
        if !matches!(self.run.role, Role::Shell | Role::Manager) {
            return;
        }
        let Some(how) = kept::mended(vault::own()) else { return };
        let now = if how == kept::Mended::New { tr("Smooth has begun with new ones.") } else { tr("A copy of them is in use now.") };
        let off = tr("What you copy is not remembered and Smooth does not look for new versions until you turn that on in the settings.");
        self.say(tr("Your settings were damaged"), &if how == kept::Mended::Copy { now.into() } else { format!("{now} {off}") });
    }
    /// What is kept here is written again with the next change, so whoever runs has to forget it too.
    fn clear(&mut self, k: Kind) {
        if k.has(Kind::Clips) {
            let mut all = std::mem::take(&mut self.st.stash);
            let gone = all.kept().map(String::from).collect();
            if k == Kind::Clips {
                // These were written here, and not copied.
                all.only_snippets();
                self.st.stash = all;
            }
            self.forget_pictures(gone);
        }
        if k.has(Kind::Lists) {
            (self.st.todos, self.st.own) = (vec![], vec![]);
            (self.unsaved.todos, self.unsaved.own) = (true, true);
            self.st.events_at = None;
        }
        if k.has(Kind::Screen) {
            (self.st.screen, self.used.1, self.unsaved.screen) = (Default::default(), util::now(), true);
        }
        kept::clear(vault::own(), k);
        self.unread.retain(|l| !k.labels().contains(l));
        if k == Kind::All {
            self.st.timer = None;
            self.timer_changed();
            if self.st.cfg.ai.claude {
                let _ = crate::install::claude_undo();
            }
            self.set(|c| *c = Config::default());
        }
        self.dirty = topic::ALL;
        self.save();
        win::call_others(Call::Reload);
    }

    fn shell(&mut self, code: u32, h: isize) {
        const ACTIVATED: [u32; 2] = [4, 0x8004];
        const FLASH: u32 = 0x8006;
        if code == FLASH && self.pass_to(h) {
            return;
        }
        if code == FLASH {
            if h != self.st.active && self.st.attention.insert(h) {
                self.dirty |= topic::APPS;
                if let Some(id) = self.st.owner.get(&h).cloned() {
                    self.poke(&id, Poke::Hop(LEAP));
                }
            }
            return;
        }
        if ACTIVATED.contains(&code) {
            self.activated();
            for s in &self.screens {
                // A tray app's own popup must be free to appear over Quick settings.
                if !self.tray_menu.as_ref().is_some_and(|menu| menu.input == s.input) {
                    s.raise();
                }
            }
        }
        self.after(Tick::Windows, 40);
    }
    /// Something is about to be started: its window is to have the keyboard.
    pub fn expect(&mut self) {
        let known = self.st.wins.iter().filter(|w| !w.minimized).map(|w| w.hwnd).collect();
        let holder = wins::foreground();
        self.passing = Some(Passing { holder, before: self.before, known });
        // Started from the bar, the keyboard is with another program, where somebody may go on typing.
        let ours = self.screens.iter().any(|s| s.input == holder);
        self.later(Tick::Passing, if ours { 15_000 } else { 5000 });
        wins::let_forward();
    }
    /// This is the window that was started, or one that wants to come forward and may not.
    fn pass_to(&mut self, h: isize) -> bool {
        let Some(p) = self.passing.take() else { return false };
        self.cancel(Tick::Passing);
        // Somebody else has the keyboard by now, most likely the right one.
        let still = wins::foreground() == p.holder && h != p.holder;
        if still {
            wins::activate(h);
        }
        still
    }
    /// Let the icon of an app feel something, wherever it can be seen.
    pub fn poke(&mut self, id: &str, p: Poke) {
        let folder = self.st.cfg.bar.folder_of(id).map(|f| f.key());
        let id = folder.as_deref().unwrap_or(id);
        for s in self.screens.iter_mut().filter(|s| s.side == Side::Here) {
            let _ = s.with(&self.st, self.motion, Slot::Bar(Island::Apps), |cx, s| s.page.poke(cx, id, p));
        }
    }
    /// The icon hops until the app has a new window, or it takes too long.
    pub fn starts(&mut self, id: &str) {
        let had = self.open_windows(id);
        self.starting.retain(|s| s.0 != id);
        // An app that is open already may only come to the front.
        self.starting.push((id.into(), had, if had > 0 { 2 } else { 8 }));
        self.later(Tick::Hop, 0);
    }
    fn open_windows(&self, id: &str) -> usize {
        self.st.tasks.iter().find(|t| t.id == id).map_or(0, |t| t.windows.len())
    }
    fn hop(&mut self) {
        let mut list = std::mem::take(&mut self.starting);
        list.retain_mut(|(id, had, left)| {
            let on = *left > 0 && self.open_windows(id) <= *had;
            if on {
                *left -= 1;
                self.poke(id, Poke::Hop(LEAP));
            }
            on
        });
        self.starting = list;
        let time = self.motion.hop();
        if !self.starting.is_empty() && !time.is_zero() {
            self.after(Tick::Hop, time.as_millis() as u64 + 40);
        }
    }
    /// Another window came to the front.
    fn activated(&mut self) {
        let h = wins::root_owner(wins::foreground());
        if self.screens.iter().any(|s| s.input == h) || h == 0 {
            return;
        }
        if self.st.active != h {
            self.screen_time();
            self.st.active = h;
            self.st.attention.remove(&h);
            self.dirty |= topic::APPS;
        }
        self.used.0 = self.st.owner.get(&h).cloned().unwrap_or_default();
    }

    pub fn message(&mut self, m: Msg) {
        let st = &mut self.st;
        match m {
            Msg::Key(k) => self.key(k),
            Msg::Players(players) => {
                st.players = players;
                self.dirty |= topic::PLAYERS;
            }
            Msg::Track(t) => {
                let new = t.as_ref().and_then(|t| t.cover.clone());
                match new {
                    Some(p) => {
                        if !st.cover.as_ref().is_some_and(|c| std::sync::Arc::ptr_eq(&c.0, &p)) {
                            let tint = smooth_core::color::accent(&p.rgba());
                            st.cover = Some((p.clone(), Bitmap::new(p.w, p.h, p.bgra.clone()), tint));
                        }
                    }
                    None => st.cover = None,
                }
                st.track = t;
                self.dirty |= topic::MEDIA;
            }
            Msg::Levels(v) => {
                let playing = st.track.as_ref().is_some_and(|t| t.playing);
                let Some(v) = active_levels(self.listening.is_some(), playing, v) else { return };
                st.levels = v;
                let flat = v == [0.0; os::audio::BANDS];
                for s in self.screens.iter().filter(|s| flat || s.has_wave()) {
                    s.levels(&v, Duration::from_millis(60));
                }
            }
            Msg::Sound(s) => {
                // While a slider is being dragged it knows better.
                let mine = matches!(&self.grab, crate::input::Grab::Slide(Slide::Volume | Slide::App(_), ..));
                if !mine && st.sound != s {
                    let turned = st.sound.device == s.device && (st.sound.volume, st.sound.muted) != (s.volume, s.muted);
                    st.sound = s;
                    self.dirty |= topic::SOUND;
                    if turned && self.bubble.1.volume(Instant::now()) {
                        self.instead_of_bubble();
                    }
                }
            }
            Msg::Net(n) => {
                if st.net != n {
                    st.net = n;
                    self.dirty |= topic::NET;
                }
                self.devices();
            }
            Msg::Screens(v) => {
                if !matches!(&self.grab, crate::input::Grab::Slide(Slide::Brightness(_), ..)) {
                    st.screens = v;
                    self.dirty |= topic::SOUND;
                }
            }
            Msg::Schemes((mode, plans)) => {
                if (st.mode, &st.plans) != (mode, &plans) {
                    (st.mode, st.plans) = (mode, plans);
                    self.dirty |= topic::POWER;
                }
            }
            Msg::InUse(v) => {
                st.in_use = v;
                self.dirty |= topic::PRIVACY;
            }
            Msg::Desktops(d) => {
                st.desktops = d;
                self.dirty |= topic::DESKTOPS | topic::VIEW;
            }
            Msg::Notes(e) => self.notes(e),
            Msg::Calls(e) => self.calls(e),
            Msg::Tray(e) => self.tray(e),
            Msg::Windows(wins::Change::List) => self.after(Tick::Windows, 40),
            Msg::Windows(wins::Change::Foreground) => {
                self.tray_foreground(false);
                if self.game {
                    self.after(Tick::Windows, 40);
                }
            }
            Msg::Windows(wins::Change::Moved) => self.after(Tick::Look, 60),
            Msg::Windows(wins::Change::Bubble(h)) => {
                self.bubble.0 = h;
                if self.bubble.1.window(Instant::now()) {
                    self.instead_of_bubble();
                }
            }
            Msg::Windows(wins::Change::Banner(up)) => {
                self.banner.is_up(up);
                if !up && !self.st.calls.is_empty() {
                    self.st.calls.clear();
                    self.dirty |= topic::NOTES;
                }
                self.one_voice();
                if up {
                    // The pill says the same, so it should not take longer.
                    self.to.notes(notify::Cmd::Look);
                }
            }
            Msg::Windows(wins::Change::Taskbar) => {
                if !self.run.trial {
                    // Also if nothing is written down about it any more: Explorer brings it up when something full screen closes, such as
                    // a remote connection, and leaves it there until something else is clicked.
                    self.keep_taskbar();
                    self.after(Tick::Cover, 300);
                }
            }
            Msg::Stats(s, top) => {
                st.cpu.push_back(s.cpu);
                st.traffic.push_back((s.down as f32, s.up as f32));
                while st.cpu.len() > 60 {
                    st.cpu.pop_front();
                }
                // Not measured is not idle.
                if s.gpus.is_empty() {
                    st.gpu.clear();
                } else {
                    st.gpu.push_back(s.gpu());
                    if st.gpu.len() > 60 {
                        st.gpu.pop_front();
                    }
                }
                while st.traffic.len() > 60 {
                    st.traffic.pop_front();
                }
                st.stats = s;
                if let Some(t) = top {
                    st.top = t;
                }
                self.dirty |= topic::STATS;
            }
            Msg::Copied(c) => self.copied(c),
            Msg::Lost(what) => self.lost(what),
            Msg::Glance(id, r) => {
                st.glances.borrow_mut().insert(id, r.map(|r| Rc::new(crate::sheet::Sheet::from(r))));
                self.dirty |= topic::VIEW | topic::LISTS;
            }
            Msg::Opened(id, styled, r) => self.sheet_came(id, &styled, r),
            Msg::Laid(n, r) => self.looks_laid(n, r),
            Msg::Dragged => self.drag_on(),
            Msg::Taken(yes) => self.taken(yes),
            Msg::Icon(k, p) => {
                // Whatever is still in use will be asked for again.
                if st.icons.borrow().len() > 500 {
                    st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:"));
                }
                st.icons.borrow_mut().insert(k, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                self.dirty |= topic::ICONS;
            }
            Msg::Apps(v) => {
                if st.apps == v {
                    return;
                }
                let gone: Vec<String> = st.apps.iter().map(|a| a.id.clone()).filter(|id| !v.iter().any(|a| a.id == *id)).collect();
                if !gone.is_empty() {
                    let mut icons = st.icons.borrow_mut();
                    for id in &gone {
                        icons.remove(id);
                    }
                    self.dirty |= topic::ICONS;
                }
                st.apps = v;
                self.mend_pins();
                self.windows();
                self.refresh_search();
                self.dirty |= topic::APPS | topic::SEARCH;
            }
            Msg::AppsChanged => {
                self.apps_changed(1200);
            }
            Msg::Uninstalled(_, name, Err(e)) => self.say(&format!("{}: {name}", tr("That did not work")), &e),
            Msg::Uninstalled(id, name, Ok(())) => {
                st.apps.retain(|a| a.id != id);
                st.icons.borrow_mut().remove(&id);
                let start = st.cfg.bar.start_pins.clone().filter(|v| v.contains(&id));
                let bar = Some(st.pins().to_vec()).filter(|v| v.contains(&id));
                if start.is_some() || bar.is_some() {
                    let without = |v: Vec<String>| v.into_iter().filter(|p| *p != id).collect::<Vec<_>>();
                    let (start, bar) = (start.map(without), bar.map(without));
                    self.set(|c| {
                        c.bar.take_out(&id);
                        c.bar.tidy_folders();
                        c.bar.start_pins = start.or(c.bar.start_pins.take());
                        c.bar.pins = bar.or(c.bar.pins.take());
                    });
                }
                self.windows();
                self.refresh_search();
                self.dirty |= topic::APPS | topic::SEARCH | topic::ICONS;
                // Its shortcut may go a moment later, so rescan once it has settled.
                self.apps_changed(2000);
                self.say(&tr("{} is uninstalled").replace("{}", &name), "");
            }
            Msg::Pins(v) => {
                st.taskbar_pins = v.iter().map(|p| p.id.clone()).collect();
                st.shortcuts = v;
                self.mend_pins();
                self.windows();
            }
            Msg::Name(exe, name) => {
                st.names.insert(exe, name);
                self.dirty |= topic::APPS | topic::STATS;
            }
            Msg::Recent(v) => {
                st.recent = v;
                self.dirty |= topic::SEARCH;
            }
            Msg::Files(q, v) => {
                if st.draft(Field::Search).trim() == q {
                    let was = st.results.clone();
                    st.results.retain(|h| !matches!(h.icon, IconRef::File(_)));
                    st.results.extend(v.iter().enumerate().map(|(i, f)| crate::search::file_hit(f, i)));
                    crate::search::sort(&mut st.results);
                    st.selected = crate::search::again(&st.results, &was, st.selected);
                    self.dirty |= topic::SEARCH;
                }
            }
            Msg::Finder(with, f) => {
                if st.cfg.search.finder == with {
                    st.finder = Some(f);
                    self.dirty |= topic::VIEW;
                }
            }
            // An answer about somewhere else, asked for before the user chose this.
            Msg::Weather(t, _) if st.cfg.weather.town.as_ref() != Some(&t) => {}
            Msg::Towns(q, _) if ![Field::Town, Field::City].iter().any(|f| st.draft(*f).trim() == q) => {}
            Msg::Events(urls, _) if st.cfg.feeds.calendars != urls => {}
            Msg::Github(user, _) if st.cfg.feeds.github != user => {}
            Msg::Weather(_, w) => match w {
                Some(w) => {
                    st.weather = Some(w);
                    self.dirty |= topic::WEATHER;
                }
                // Perhaps there is no network yet.
                None => self.later(Tick::Weather, 60_000),
            },
            Msg::Towns(q, v) => {
                (st.towns, st.towns_for) = (v, q);
                self.dirty |= topic::VIEW;
            }
            Msg::Events(_, v) => {
                st.events = v;
                self.dirty |= topic::AGENDA;
            }
            Msg::Github(_, v) => {
                st.github = v;
                self.dirty |= topic::GITHUB;
            }
            Msg::Limits(accounts, found) => {
                if st.found.codex_since != found.codex_since {
                    // A new account's lower usage is not a reset of the previous plan.
                    self.used_up.retain(|(id, _, _), _| id != "codex");
                }
                if st.accounts != accounts || st.found != found {
                    (st.accounts, st.found) = (accounts, found);
                    self.dirty |= topic::LIMITS;
                }
                if !self.desk() {
                    self.limits();
                }
            }
            Msg::Release(a) => self.newest(a),
            Msg::Fetched(v) => {
                if st.update.busy() {
                    st.update.stage = Stage::Fetching(v);
                    self.dirty |= topic::UPDATE;
                }
            }
            Msg::Updated(Ok(())) if self.run.role.desk() => self.renewed(),
            Msg::Updated(Err(e)) if self.run.role.desk() => {
                st.update.stage = Stage::Failed(e);
                self.dirty |= topic::UPDATE;
            }
            Msg::Chosen(d, path) => self.chosen(d, path),
            Msg::Done(d, r) => self.done(d, r),
            Msg::Known(what, answer) => self.known(what, answer),
            Msg::Pinned { id, names, left, bad } => self.pinned_on(id, names, left, bad),
            Msg::NotesOut(done) => self.notes_are_out(done),
            Msg::NotesIn(read) => self.notes_are_in(read),
            Msg::Things(t) => {
                if st.desk.things != t {
                    st.desk.things = t;
                    self.dirty |= topic::VIEW;
                }
            }
            Msg::Before(v) => {
                if st.desk.before != v {
                    st.desk.before = v;
                    self.dirty |= topic::VIEW;
                }
            }
            Msg::Updated(Ok(())) => {
                st.update.stage = Stage::Ready;
                self.dirty |= topic::UPDATE;
                self.quit();
            }
            Msg::Updated(Err(e)) => {
                if self.panel() != Some(&What::Update) {
                    self.say(tr("That did not work"), &e);
                }
                self.st.update.stage = Stage::Failed(e);
                self.dirty |= topic::UPDATE;
            }
            Msg::Agents(now) => {
                if now != st.agents {
                    self.agents(now);
                }
            }
            Msg::MovedIn(v) => self.moved_in(v),
            Msg::Startup(list, bad) => self.startup_read(list, bad),
            Msg::Debloat(found, bad) => self.debloat_read(found, bad),
            Msg::Removed(e, done) => self.removed(e, done),
            Msg::Wallpaper(small, accent, blurred) => {
                st.wallpaper = Some(Bitmap::new(small.w, small.h, small.bgra));
                self.walls = blurred.into_iter().map(|(id, p)| (id, Bitmap::new(p.w, p.h, p.bgra))).collect();
                let accent = accent.unwrap_or(smooth_core::color::rgb(0x7aa2f7));
                let glass = !self.walls.is_empty();
                if accent != st.accent || glass {
                    st.accent = accent;
                    self.look();
                    self.restyle();
                }
                self.dirty |= topic::WALL;
            }
            Msg::Wallpapers(v) => {
                st.wallpapers = v;
                self.dirty |= topic::WALL;
            }
            Msg::ChosenIcon(id, path) => self.set(move |c| {
                c.bar.icons.insert(id.clone(), path.clone());
            }),
            Msg::NotOpened(name) => self.say(tr("That did not open"), &name),
            Msg::Picked(p) => self.picked(p),
            Msg::Words(t, for_board) => self.words_read(t, for_board),
            Msg::Reader(turn, r) => self.read(turn, r),
        }
    }

    // The desktop around.

    /// Everything about how it looks: language, colours, motion.
    pub fn look(&mut self) {
        let (cfg, sys) = (&self.st.cfg, self.st.look);
        smooth_core::i18n::set_language(smooth_core::i18n::resolve(&cfg.general.language, sys.language));
        smooth_core::i18n::set_typed(&util::typed_languages());
        smooth_core::i18n::set_short_date(&util::short_date());
        self.gfx.shared.set_locale(smooth_core::i18n::tag());
        let dark = match cfg.look.theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::Auto => sys.dark,
        };
        let accent = match cfg.look.accent.as_str() {
            "windows" => sys.accent.map(|c| smooth_core::color::readable(smooth_core::color::rgb(c))),
            c => Color::parse(c),
        };
        let accent = accent.unwrap_or(self.st.accent);
        self.motion = Motion {
            style: if cfg.look.style == MotionStyle::Calm { Style::Calm } else { Style::Springy },
            speed: match cfg.look.speed {
                MotionSpeed::Relaxed => Speed::Relaxed,
                MotionSpeed::Normal => Speed::Normal,
                MotionSpeed::Snappy => Speed::Snappy,
            },
            reduced: !sys.animations,
        };
        self.st.pal = Palette::new(dark, accent, cfg.look.tint);
    }
    /// Without transparency in Windows there is nothing to blur.
    fn solid(&self) -> bool {
        !self.st.look.transparency || self.st.cfg.look.glass == Glass::Solid
    }
    fn wallpaper_glass(&self) -> bool {
        self.st.cfg.look.glass == Glass::Wallpaper || (self.st.cfg.look.glass == Glass::Live && !util::win11())
    }
    pub fn restyle(&mut self) {
        if self.run.role == win::Role::Manager {
            for s in &mut self.screens {
                let _ = s.restyle(&self.st, self.motion, true, None);
                let c = self.st.pal.solid;
                let byte = |v: f32| (v * 255.0).round() as u8;
                win::dress(s.input, crate::desk::TITLE, self.st.pal.dark, (byte(c.r), byte(c.g), byte(c.b)));
            }
            self.dirty = topic::ALL;
            return;
        }
        let clock = self.run.role == win::Role::Clock;
        let solid = self.solid() || clock && self.st.cfg.clock.ground == smooth_core::config::Ground::Solid;
        let use_wall = self.wallpaper_glass();
        for s in &mut self.screens {
            let wall = self.walls.get(&s.m.id).filter(|_| use_wall);
            let _ = s.restyle(&self.st, self.motion, solid, wall);
        }
        self.dirty = topic::ALL;
    }
    pub fn wallpaper(&self) {
        let v = if self.wallpaper_glass() && self.run.role != win::Role::Manager { self.screens.iter().map(|s| (s.m.id, s.m.x, s.m.y, s.m.w, s.m.h)).collect() } else { vec![] };
        let main = self.screens.first().map_or((0, 0), |s| (s.m.x + s.m.w / 2, s.m.y + s.m.h / 2));
        jobs::wallpaper(&self.link, main, v);
    }

    fn monitors(&self) -> Vec<util::Monitor> {
        let all = util::monitors();
        match self.run.screens {
            0 if self.st.cfg.bar.all_screens => all,
            0 => all.into_iter().take(1).collect(),
            bits => all.into_iter().enumerate().filter(|(n, _)| bits >> n & 1 == 1).map(|m| m.1).collect(),
        }
    }
    fn build(&mut self) -> Result<()> {
        self.screens.clear();
        for m in self.monitors() {
            self.screens.push(Overlay::new(&self.gfx, &self.st, &m)?);
        }
        for s in &self.screens {
            crate::drop::accept(s.input);
        }
        self.st.monitor = self.screens.first().map_or(0, |s| s.m.id);
        self.st.main = self.st.monitor;
        self.sharp_icons();
        self.restyle();
        // Both take a while to answer, and the panel that shows them should open complete.
        let _ = self.to.light.send(power::Cmd::Refresh);
        let _ = self.to.power.send(power::Pick::Refresh);
        Ok(())
    }
    /// Icons as large as these screens need them.
    pub fn sharp_icons(&self) {
        let px = if self.screens.iter().any(|s| s.scale > 1.55) { 96 } else { 64 };
        if crate::icons::SIZE.swap(px, Relaxed) != px {
            self.st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:"));
        }
    }
    /// Screens came, went or changed size.
    fn rebuild(&mut self) {
        if self.desk() {
            let new = self.gfx.recover();
            if self.run.role.floats() {
                return self.place_widget();
            }
            if new {
                self.restyle();
            }
            return self.fit_window();
        }
        let same = {
            let now = self.monitors();
            now.len() == self.screens.len() && now.iter().zip(&self.screens).all(|(a, b)| *a == b.m)
        };
        if same {
            if self.gfx.recover() {
                for s in &mut self.screens {
                    s.recover_thumbs();
                }
                self.restyle();
            } else {
                for s in &mut self.screens {
                    s.check_thumbs();
                }
            }
            if self.shown.held.is_none() {
                self.screens.iter_mut().for_each(|s| s.check_strip(&self.st));
            }
            return;
        }
        self.start_over();
    }
    pub fn start_over(&mut self) {
        (self.shown, self.hover, self.pointer, self.focus, self.switch_cursor) = (Shown::default(), None, None, None, None);
        (self.grab, self.hold) = (crate::input::Grab::None, None);
        (self.st.carried, self.st.moving) = (None, None);
        // Nothing is open any more, by itself or otherwise.
        self.soft = false;
        self.gfx.recover();
        if self.build().is_ok() {
            if self.failed >= GIVE_BACK {
                self.take_over();
            } else {
                self.reserve();
            }
            self.failed = 0;
        } else {
            self.after(Tick::Display, 2000);
            self.failed += 1;
            if self.failed == GIVE_BACK && !self.run.trial {
                // Nothing to show, so nobody should have to do without the real one.
                keys::stop();
                tray::stop();
                taskbar::give_back(Duration::ZERO);
                self.later(Tick::Icons, SETTLED);
            }
        }
        self.one_voice();
        self.wallpaper();
        self.look_around();
    }

    /// Whether the pill tells what the banners of Windows would.
    fn speaks_for_windows(&self) -> bool {
        let tells = self.st.cfg.hides_banners() && self.to.notes.is_some() && !self.st.notes_denied;
        // In a game nothing of ours is in the way, so nothing of ours can take their place.
        tells && !self.desk() && !self.run.trial && !self.run.hands_off && !self.game && self.failed < GIVE_BACK
    }
    /// Let either the pill or Windows tell of a notification, not both.
    fn one_voice(&mut self) {
        if self.desk() || self.run.trial || self.run.hands_off {
            return;
        }
        let speaks = self.speaks_for_windows();
        if speaks && !std::mem::replace(&mut self.speaks, speaks) {
            // An alarm that is there already would be out of sight and still ring.
            let _ = self.to.calls.send(calls::Cmd::Look);
        }
        self.speaks = speaks;
        if speaks && !self.banner.may_be_seen(Instant::now()) {
            banners::hide();
        } else {
            banners::show();
            if !self.st.calls.is_empty() {
                self.st.calls.clear();
                self.dirty |= topic::NOTES;
            }
        }
    }
    /// What there is to answer now.
    fn calls(&mut self, e: calls::Event) {
        if !self.speaks {
            return;
        }
        let mut all = e.all;
        if !all.is_empty() {
            self.banner.is_up(true);
        }
        if e.failed || !all.iter().all(calls::Call::whole) {
            // Windows has all of its buttons.
            self.banner.rings(Instant::now());
            self.one_voice();
            self.later(Tick::Banner, smooth_core::banner::AHEAD.as_millis() as u64 + 100);
            return;
        }
        if self.banner.may_be_seen(Instant::now()) {
            return;
        }
        if let Some((key, _)) = self.answered.as_ref().filter(|a| a.1.elapsed() < Duration::from_secs(3)) {
            all.retain(|c| c.key != *key);
        }
        for c in &mut all {
            if let Some(old) = self.st.calls.iter().find(|o| o.key == c.key && o.choices == c.choices) {
                c.chosen = old.chosen;
            }
        }
        if let Some(new) = all.iter().rfind(|c| !self.st.calls.iter().any(|o| o.key == c.key)) {
            let buttons = new.buttons.join(", ");
            crate::uia::announce(self, &format!("{}: {}. {}. {buttons}", new.app, new.title, new.body));
            // It matters more than what the pill is saying.
            self.st.toast = None;
        }
        if all != self.st.calls {
            self.st.calls = all;
            self.dirty |= topic::NOTES;
        }
        if !self.st.calls.is_empty() {
            self.later(Tick::Banner, 3000);
        }
    }
    /// It leaves the pill at once. If that does not work it comes back, or Windows shows its own.
    pub fn answer(&mut self, key: &str, how: impl FnOnce(calls::Call) -> calls::Cmd) {
        if let Some(i) = self.st.calls.iter().position(|c| c.key == key) {
            self.answered = Some((key.into(), Instant::now()));
            let _ = self.to.calls.send(how(self.st.calls.remove(i)));
            self.dirty |= topic::NOTES;
        }
    }
    /// Something other than the keys has changed the volume, and Windows is about to say so.
    fn instead_of_bubble(&mut self) {
        // Whoever leaves the volume keys to Windows wants its bubble, and in a game nothing of ours is in the way.
        if keys::VOLUME.load(Relaxed) && !self.game {
            wins::hide_bubble(self.bubble.0);
            self.volume_shown();
        }
    }
    fn take_keys(&self) {
        if self.desk() {
            return;
        }
        let g = &self.st.cfg.general;
        let on = !self.run.trial && !self.game;
        let win_only = !self.run.trial && self.game && g.win_key;
        keys::WIN_ONLY.store(win_only, Relaxed);
        keys::WIN.store(on && g.win_key, Relaxed);
        let alt_tab = !self.run.trial && g.alt_tab;
        keys::ALT_TAB.store(alt_tab, Relaxed);
        keys::VOLUME.store(on && g.media_keys, Relaxed);
        // The list of Windows does the job when ours has nothing to show.
        let clips = g.clips_key && self.st.cfg.feeds.clipboard;
        keys::CLIPS.store(on && clips, Relaxed);
        keys::NOTES.store(on && self.st.cfg.home.notifications, Relaxed);
        let new_note = self.st.cfg.stickies.key;
        keys::NEW_NOTE.store(on && new_note, Relaxed);
        if win_only || alt_tab || on && (g.win_key || g.media_keys || clips || new_note) {
            keys::start(self.link.post(Msg::Key));
        } else {
            keys::stop();
        }
    }
    /// Hide the taskbar, take the keys: whatever the settings say.
    pub fn take_over(&mut self) {
        if self.desk() {
            return;
        }
        self.take_keys();
        let g = &self.st.cfg.general;
        let on = !self.run.trial;
        if on && g.replace_taskbar {
            taskbar::hide();
            self.after(Tick::Cover, 500);
            // Better before there is a tray host of ours in between, but not at any price.
            taskbar::finish(Duration::from_millis(300));
            tray::start(self.link.post(Msg::Tray));
        } else if on {
            tray::stop();
            taskbar::give_back(Duration::ZERO);
            self.st.tray.clear();
        }
        self.one_voice();
        self.reserve();
    }
    /// Keep maximised windows off the bar, or keep an eye on whether they reach it.
    fn reserve(&mut self) {
        let c = &self.st.cfg;
        wins::FOLLOW.store(c.bar.hide == Hide::Covered, Relaxed);
        let on = c.bar.reserve_space && c.bar.hide == Hide::Never && c.general.replace_taskbar && !self.run.trial;
        for s in &mut self.screens {
            s.reserve(&self.st, on);
        }
        self.later(Tick::Icons, SETTLED);
    }

    pub fn refresh_apps(&mut self) {
        if self.apps_at.is_none_or(|t| t.elapsed().as_secs() > 600) {
            self.apps_at = Some(Instant::now());
            jobs::apps(&self.link);
        }
    }
    /// Look at the apps again in `ms`, and twice more: Windows takes some seconds to put a new shortcut into its own
    /// list, or to drop one, and does not say when it has.
    fn apps_changed(&mut self, ms: u64) {
        self.apps_at = None;
        self.apps_again = vec![10_000, 4000];
        self.later(Tick::Apps, ms);
    }
    fn refresh_search(&mut self) {
        if self.panel() != Some(&What::Start) {
            return;
        }
        let q = self.st.draft(Field::Search).to_string();
        if q.trim().is_empty() {
            return;
        }
        let now = crate::search::refresh(&self.st, &q, &self.st.results);
        self.st.selected = crate::search::again(&now, &self.st.results, self.st.selected);
        self.st.results = now;
    }

    /// Exchange pins that cannot be started for the apps they stand for.
    fn mend_pins(&mut self) {
        let st = &mut self.st;
        let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let mend = |v: &[String]| smooth_core::tasks::mend(v, &st.shortcuts, &apps);
        // Folders, profiles and window layouts name apps too.
        let mut new = st.cfg.clone();
        new.mend(mend);
        st.taskbar_pins = mend(&st.taskbar_pins);
        if self.run.role.desk() {
            // The bar does the same, and one of us is enough to change the settings.
            return;
        }
        self.set(|c| *c = new);
    }

    /// Read the list of windows and match them with apps.
    pub fn windows(&mut self) {
        let list = self.lister.list();
        let st = &mut self.st;
        let owner = owners(st, &list);
        let pairs: Vec<(isize, String)> = list.iter().map(|w| (w.hwnd, owner[&w.hwnd].clone())).collect();
        let pins = st.pins().to_vec();
        if st.cfg.bar.pins.is_none() && self.pins_were != pins {
            // The taskbar's pins arrive after the first look at the windows, and again with better ids. An arrangement
            // of one's own is in the settings.
            smooth_core::tasks::pins_first(&mut st.order, &pins);
            self.pins_were.clone_from(&pins);
        }
        let tasks = smooth_core::tasks::arrange(&mut st.order, &pins, &pairs, &st.cfg.bar.hidden_apps);
        for id in owner.values() {
            if id.contains(":\\") && !st.apps.iter().any(|a| a.id == *id) && !st.names.contains_key(id) {
                st.names.insert(id.clone(), util::file_stem(id));
                jobs::describe(&self.link, id.clone());
            }
        }
        for t in smooth_core::tasks::opened(&st.tasks, &tasks).filter(|t| t.id.contains(":\\") && st.icons.borrow().contains_key(&t.id)) {
            // Its picture was looked for while there was no window to ask.
            self.to.loader.load(t.id.clone(), t.windows.first().copied());
        }
        if tasks != st.tasks || list != st.wins {
            self.dirty |= topic::APPS;
        }
        st.attention.retain(|h| owner.contains_key(h));
        if self.switch_all.iter().any(|h| !owner.contains_key(h)) {
            self.switch_all.retain(|h| owner.contains_key(h));
            st.switch_among(|h| owner.contains_key(&h));
            self.dirty |= topic::VIEW;
        }
        (st.wins, st.owner, st.tasks) = (list, owner, tasks);
        self.after(Tick::Profile, 300);
        self.activated();
        // The last window of the app that is being looked at is gone, so there is nothing to look at.
        if matches!(self.panel(), Some(What::Windows(id)) if !self.st.owner.values().any(|o| o == id)) {
            self.close(!self.soft);
        }
        if let Some(p) = &self.passing {
            if let Some(h) = self.st.wins.iter().find(|w| !w.minimized && !p.known.contains(&w.hwnd)).map(|w| w.hwnd) {
                self.pass_to(h);
            }
        }
    }

    fn keep_taskbar(&self) {
        if !self.run.trial && !self.desk() && self.st.cfg.general.replace_taskbar {
            taskbar::keep();
        }
    }
    /// Step aside on screens where something covers everything; respect the Start and switcher preferences in games.
    pub fn look_around(&mut self) {
        if self.desk() {
            return;
        }
        let foreground = wins::foreground();
        // Start takes focus from the game. Keep checking the window it will return to.
        let front = if self.game && self.panel().is_some() && self.before != 0 && self.screens.iter().any(|s| s.input == foreground) { self.before } else { foreground };
        let mut covered: Vec<isize> = vec![];
        self.reached.clear();
        for s in &self.screens {
            let reaches = |w: &wins::Win| !w.minimized && wins::reaches(w.hwnd, s.m.id, s.area(&self.st));
            if self.st.cfg.bar.hide == Hide::Covered && self.st.wins.iter().any(reaches) {
                self.reached.push(s.m.id);
            }
            // What is in front on that screen decides, not only what has the keyboard.
            let top = self.st.wins.iter().find(|w| w.monitor == s.m.id && !w.minimized).map(|w| w.hwnd);
            if [Some(front), top].into_iter().flatten().any(|h| wins::fullscreen(h) == Some(s.m.id)) {
                covered.push(s.m.id);
            }
        }
        let front_is_game = !covered.is_empty() && {
            let exe = self.st.wins.iter().find(|w| w.hwnd == front).map(|w| w.exe.to_lowercase()).unwrap_or_default();
            let known = exe.contains("\\steamapps\\common\\") || self.st.cfg.games.has(&exe) || wins::listed_game(&exe);
            wins::fullscreen(front).is_some() && known || wins::game_running()
        };
        let front_is_shell_overlay = self.game && !front_is_game && wins::shell_overlay(front);
        let game = step_aside_game(self.st.cfg.games.step_aside, self.game, !covered.is_empty(), front_is_game, front_is_shell_overlay);
        if game != self.game {
            self.game = game;
            if game {
                self.close(false);
                self.take_keys();
                self.one_voice();
            } else {
                self.take_over();
            }
            for s in &self.screens {
                s.vanish(game);
            }
            self.dirty |= topic::CLOCK;
        }
        if let Some(m) = self.revealed {
            // Shown by the pointer at the edge; hidden again once the pointer is elsewhere.
            let near = !covered.contains(&m) && self.screens.iter().any(|s| s.m.id == m && self.near(s));
            let busy = self.shown.panel.is_some() || self.shown.menu.is_some() || !matches!(self.grab, crate::input::Grab::None) || self.in_tray_menu();
            if !near && !busy {
                self.revealed = None;
            } else {
                self.after(Tick::Look, 400);
            }
        }
        self.covered = covered;
        // The settings stay open next to other windows, but not on top of a video.
        if self.shown.panel.as_ref().is_some_and(|p| matches!(p.what, What::Settings(_)) && wins::fullscreen(front) == Some(p.monitor)) {
            self.close(false);
        }
        self.aside();
    }
    /// Show as much of the bar on each screen as is wanted there.
    pub fn aside(&mut self) {
        if self.desk() {
            // The settings may say that the bar hides. This is not the bar.
            return;
        }
        for n in 0..self.screens.len() {
            let id = self.screens[n].m.id;
            let full = self.covered.contains(&id) || self.game && self.covered.is_empty();
            self.screens[n].keep_off(&self.st, full);
            let s = &self.screens[n];
            let away = full || self.st.cfg.bar.hide == Hide::Always || self.reached.contains(&id);
            // It does not leave from under the pointer, except for something that is full screen.
            if away && !full && s.side == Side::Here && self.revealed.is_none() && self.near(s) {
                self.revealed = Some(id);
                self.after(Tick::Look, 400);
            }
            let s = &self.screens[n];
            let panel = self.shown.panel.as_ref().filter(|p| p.monitor == id).map(|p| in_the_middle(&p.what));
            let cargo = self.shown.cargo.as_ref().is_some_and(|c| s.concerns(c)) || self.taking.as_ref().is_some_and(|t| s.touches(t.size, t.at));
            let menu = self.shown.menu.as_ref().is_some_and(|p| p.monitor == id);
            // A screenshot preview can float above the pill while the other islands stay hidden.
            let shot = panel.is_some() && self.panel() == Some(&What::Shot);
            // Nor does the pill, while it is pointed at.
            let pointed = s.side == Side::Pill && matches!(self.hover, Some((w, Slot::Bar(Island::Pill), _)) if w == s.input);
            let side = Side::of(Scene {
                away,
                revealed: self.revealed == Some(id),
                used: panel.is_some() && self.panel() == Some(&What::Customize) || panel == Some(false) && !shot || panel.is_none() && menu,
                middle: panel == Some(true) || cargo || self.shown.picker.as_ref().is_some_and(|p| p.monitor == id),
                news: pointed || shot || self.news(full),
            });
            if s.side != side {
                let from = self.along(&self.screens[n]);
                self.screens[n].step_aside(&self.st, self.motion, side, from);
                self.dirty |= topic::CLOCK;
            }
            if pointed {
                self.after(Tick::Look, 400);
            }
        }
    }
    /// Has the pill something to say that is worth coming out for? Over a video only the volume is.
    fn news(&self, full: bool) -> bool {
        let (st, now) = (&self.st, Instant::now());
        let secs = Duration::from_secs(st.cfg.alerts.seconds as u64);
        // A code is offered for longer than anyone wants the pill in the way.
        let code = st.code.as_ref().is_some_and(|c| c.until > now && (c.copied || c.until - now + secs > CODE));
        let shot = st.shot.is_some_and(|s| s.until > now);
        // Windows does not keep an alarm back either.
        st.volume_until.is_some_and(|t| t > now) || st.ringing().is_some() || !full && (shot || st.toast.as_ref().is_some_and(|t| t.until > now) || code)
    }
    /// Where the pointer is on the desktop. Automatic checks only pretend to have one.
    pub fn pointer(&self) -> (i32, i32) {
        if self.run.hands_off {
            self.last
        } else {
            util::cursor()
        }
    }
    /// How far the pointer is from the edge the bar is at, if it is on that screen.
    pub fn depth(&self, s: &Overlay) -> Option<i32> {
        let (x, y) = self.pointer();
        (util::monitor_at(x, y) == s.m.id).then_some(match self.st.cfg.bar.edge {
            Edge::Bottom => s.m.y + s.m.h - y,
            Edge::Top => y - s.m.y,
            Edge::Left => x - s.m.x,
            Edge::Right => s.m.x + s.m.w - x,
        })
    }
    /// Where along the bar the pointer is, if it is on that screen.
    fn along(&self, s: &Overlay) -> Option<f32> {
        let (x, y) = self.pointer();
        (util::monitor_at(x, y) == s.m.id).then(|| self.st.cfg.bar.edge.along(s.desktop_point(x, y).0, s.desktop_point(x, y).1))
    }
    pub fn at_edge(&self, s: &Overlay) -> bool {
        self.depth(s).is_some_and(|d| (d as f32) <= (6.0 * s.scale).max(4.0))
    }
    fn near(&self, s: &Overlay) -> bool {
        self.depth(s).is_some_and(|d| (d as f32) < 80.0 * s.scale)
    }

    pub fn power(&mut self) -> bool {
        let before = self.st.battery;
        let b = power::battery();
        if b != before {
            self.st.battery = b;
            self.dirty |= topic::POWER;
            if before.is_none() && !self.desk() {
                self.start_beside(Role::Battery, false);
            }
        }
        power_source_changed(before, b)
    }
    fn refresh_power(&mut self) {
        let _ = self.to.power.send(power::Pick::Refresh);
        let _ = self.to.light.send(power::Cmd::Refresh);
    }
    /// Give the time since the last look to the app that was in front, unless nobody was there.
    fn screen_time(&mut self) {
        if self.desk() {
            return;
        }
        let now = util::now();
        let secs = now - self.used.1;
        self.used.1 = now;
        // Whoever watches a film touches nothing for hours. The screen going dark ends that too.
        let watching = || wins::fullscreen(wins::foreground()).is_some() || self.st.plays(&self.used.0);
        if self.visible && (1..=300).contains(&secs) && !self.used.0.is_empty() && (util::idle_seconds() < 180 || watching()) {
            let id = self.used.0.clone();
            self.st.screen.add(self.st.today(), &id, secs);
            self.unsaved.screen = true;
            self.after(Tick::Save, 60_000);
            self.dirty |= topic::SCREEN;
        }
    }

    // Panels.

    pub fn panel(&self) -> Option<&What> {
        self.shown.panel.as_ref().map(|p| &p.what)
    }
    /// The screen to open something on when nobody said which.
    pub fn here(&self) -> isize {
        let (x, y) = util::cursor();
        let m = util::monitor_at(x, y);
        if self.screens.iter().any(|s| s.m.id == m) {
            m
        } else {
            self.st.monitor
        }
    }
    pub fn screen(&self, id: isize) -> Option<&Overlay> {
        self.screens.iter().find(|s| s.m.id == id)
    }

    /// Open a panel. `from`: what it belongs to; found out when not given.
    pub fn open(&mut self, what: What, monitor: Option<isize>, from: Option<Rect>) {
        self.clear_tray_menu();
        self.close_menu();
        self.cancel(Tick::Unhover);
        // A screen that has just lost its bar cannot show anything.
        let monitor = monitor.filter(|m| self.screen(*m).is_some()).unwrap_or_else(|| match &self.shown.panel {
            Some(p) => p.monitor,
            None => self.here(),
        });
        let island = match &what {
            What::Widget(i) => *i,
            What::Weather | What::Quick(_) => Island::Status,
            What::Start if self.st.cfg.bar.floats() => Island::Apps,
            What::Windows(_) | What::Folder(_) => Island::Apps,
            _ => Island::Pill,
        };
        let from = from.or_else(|| {
            let s = self.screen(monitor)?;
            let folder = matches!(what, What::Folder(_));
            if !folder && (!self.st.cfg.bar.floats() || crate::overlay::panel_owner(&what).is_none()) {
                return s.island(island).or_else(|| s.island(Island::Pill));
            }
            // Keyboard shortcuts and deeper Quick settings pages use the same button as a click.
            let target = if matches!(what, What::Quick(_)) { &What::Quick(Quick::Main) } else { &what };
            let bar = s.surface(Slot::Bar(island)).or_else(|| s.surface(Slot::Bar(Island::Pill)))?;
            let button = bar.page.out.spots.iter().find(|b| matches!(&b.act, Act::Toggle(w) if w == target));
            Some(button.map_or(bar.rect, |b| b.r.offset(bar.rect.x, bar.rect.y)))
        });
        if self.game && matches!(what, What::Start | What::Switcher) {
            if let Some(screen) = self.screen(monitor) {
                screen.vanish(false);
            }
        }
        let fresh = self.panel() != Some(&what);
        self.st.reader = None;
        let was = std::mem::take(&mut self.soft);
        self.shown.panel = Some(Panel { what: what.clone(), monitor, from: from.unwrap_or(rect(0.0, 0.0, 0.0, 0.0)) });
        let passing = self.passing.take();
        self.shown.tip = None;
        self.st.monitor = monitor;
        self.focus = None;
        self.set_field(None);
        if matches!(what, What::Settings(_) | What::Manager(_)) {
            // Whoever goes to a page is done with looking for it.
            self.st.drafts.remove(&Field::Find);
        }
        if fresh {
            self.switch_cursor = matches!(what, What::Switcher).then(|| self.pointer());
        }
        if fresh || was {
            self.prepare(&what);
            self.look_at_startup();
            self.look_at_debloat();
            self.look_at_finder();
        }
        self.dirty |= topic::VIEW;
        // A game can keep recentering the pointer until it loses foreground focus.
        let switcher = what == What::Switcher;
        // The widget and the clock are just there. The widget takes the keyboard when somebody wants to write in it.
        if !self.run.hands_off && !self.run.role.floats() && (!switcher || self.game || wins::fullscreen(wins::foreground()).is_some() || win::cursor_confined()) {
            if let Some(h) = self.screen(monitor).map(|s| s.input) {
                let front = wins::foreground();
                if front == h {
                    // Something was started a moment ago, and the keyboard is still here.
                    self.before = whose(front, true, self.before, passing.map(|p| p.before));
                } else {
                    let ours = self.screens.iter().any(|s| s.input == front);
                    self.before = whose(front, ours, self.before, passing.map(|p| p.before));
                    win::focus(h);
                }
                if switcher && wins::foreground() == h {
                    win::release_cursor();
                    self.switch_cursor = Some(self.pointer());
                }
            }
        }
    }
    /// Open by pointing: no keyboard, and it leaves with the pointer.
    pub fn open_soft(&mut self, what: What, monitor: isize, from: Rect) {
        self.shown.panel = Some(Panel { what, monitor, from });
        self.shown.tip = None;
        self.soft = true;
        self.dirty |= topic::VIEW;
    }
    /// Have ready what a panel is going to show.
    fn prepare(&mut self, w: &What) {
        self.st.mixer = false;
        let watch = matches!(w, What::Quick(Quick::Sound));
        let _ = self.to.audio.send(audio::Cmd::Watch(watch));
        match w {
            What::Start => {
                self.st.drafts.insert(Field::Search, TextBox::default());
                (self.st.results, self.st.selected) = (vec![], 0);
                self.set_field(Some(Field::Search));
                self.refresh_apps();
                if self.st.cfg.search.recent {
                    jobs::recent(&self.link);
                }
            }
            What::Clips | What::Board => self.open_clips(),
            What::Stickies => self.fill_stickies(),
            What::Snippet(id) => self.open_snippet(*id),
            What::Folder(id) => {
                let name = self.st.cfg.bar.folder(id).map_or("", |f| &f.name);
                let name = TextBox::new(name);
                self.st.drafts.insert(Field::Folder, name);
            }
            What::Home => {
                self.st.now = util::local_now();
                (self.st.day, self.st.events_at) = (self.st.today(), None);
            }
            What::Quick(q) => {
                let _ = self.to.power.send(power::Pick::Refresh);
                let _ = self.to.light.send(power::Cmd::Refresh);
                match q {
                    Quick::Wifi | Quick::Bluetooth => {
                        self.forget_password();
                        self.after(Tick::Rescan, 0);
                    }
                    Quick::Main => {
                        let _ = self.to.net.send(net::Cmd::Refresh);
                    }
                    _ => {}
                }
            }
            What::Update if self.st.update.release.is_none() => self.look_for_update(),
            What::Widget(Island::Wallpaper) => jobs::wallpapers(&self.link),
            What::Widget(Island::Ai) => self.after(Tick::Limits, 0),
            What::Widget(Island::ScreenTime) => {
                self.st.screen_day = 0;
                self.screen_time();
            }
            What::Widget(Island::Memory | Island::Cpu | Island::Gpu | Island::Disk | Island::Network) => {
                self.st.top.clear();
                self.later(Tick::Stats, 0);
            }
            What::Settings(_) | What::Manager(_) | What::Gadget => {
                if !self.desk() {
                    self.look_at_shell();
                }
                self.fill_fields();
                self.st.autostart = crate::install::autostart();
                self.st.claude_ready = crate::install::claude_ready();
            }
            _ => {}
        }
    }
    /// Fields that hold a setting show what it is, except the one somebody is typing in.
    pub fn fill_fields(&mut self) {
        let c = &self.st.cfg;
        let own = |c: &String| if c.starts_with('#') { c.clone() } else { String::new() };
        let mut all = vec![
            (Field::Name, c.general.name.clone()),
            (Field::Font, c.look.font.clone()),
            (Field::ClockFont, c.clock.font.clone()),
            (Field::ClockColor, own(&c.clock.color)),
            (Field::ClockBack, own(&c.clock.back)),
            (Field::Github, c.feeds.github.clone()),
        ];
        for p in &c.profiles.list {
            all.push((Field::Profile(p.id), p.name.clone()));
            all.push((Field::Hours(p.id), format!("{} – {}", self.st.clock(p.from as i64), self.st.clock(p.to as i64))));
        }
        all.extend(c.windows.layouts.iter().map(|l| (Field::Layout(l.id), l.name.clone())));
        for b in &c.bar.buttons {
            all.push((Field::ButtonName(b.id), b.name.clone()));
            all.push((Field::ButtonDoes(b.id), if b.does == smooth_core::buttons::Does::App { self.st.app_name(&b.target) } else { b.target.clone() }));
        }
        for (f, t) in all {
            if self.st.field != Some(f) {
                self.st.drafts.insert(f, TextBox::new(&t));
            }
        }
    }
    /// Close what is open. `back`: return the keyboard to whoever had it.
    pub fn close(&mut self, back: bool) {
        if self.desk() {
            // What fills the window stays as long as the window does.
            self.close_menu();
            self.shown.tip = None;
            self.set_field(None);
            if back && self.run.role.borrows() {
                self.give_back();
            }
            return;
        }
        self.clear_tray_menu();
        self.close_menu();
        self.shown.tip = None;
        let Some(p) = self.shown.panel.take() else { return };
        self.st.reader = None;
        self.st.startup = None;
        self.st.debloat = None;
        if p.what == What::Switcher {
            self.clear_switch();
        }
        self.commit_field();
        self.set_field(None);
        self.forget_password();
        if matches!(p.what, What::Welcome(_)) && !self.st.cfg.general.welcomed {
            self.set(|c| c.general.welcomed = true);
        }
        let _ = self.to.audio.send(audio::Cmd::Watch(false));
        self.focus = None;
        self.soft = false;
        self.switch_cursor = None;
        self.dirty |= topic::VIEW;
        self.later(Tick::Trim, 5000);
        let mine = wins::foreground();
        if back && self.screens.iter().any(|s| s.input == mine) {
            // The window that was in front may be the one that was just closed, or nobody knows it.
            let next = Some(self.before).filter(|w| *w != 0 && wins::exists(*w)).or_else(|| self.st.wins.iter().find(|w| !w.minimized && wins::exists(w.hwnd)).map(|w| w.hwnd));
            if let Some(w) = next {
                wins::activate(w);
            }
        }
        self.before = 0;
        if self.game {
            if let Some(screen) = self.screen(p.monitor) {
                screen.vanish(true);
            }
        }
    }
    pub fn forget_password(&mut self) {
        self.st.wifi_ask = None;
        self.st.drafts.remove(&Field::WifiPassword);
    }
    pub fn close_menu(&mut self) {
        if self.shown.menu.take().is_some() {
            self.focus = None;
            self.dirty |= topic::VIEW;
            if self.run.role.borrows() && self.st.field.is_none() {
                // It took the keyboard only for the menu.
                self.give_back();
            }
        }
    }
    pub fn open_menu(&mut self, what: What, monitor: isize, x: f32, y: f32) {
        self.clear_tray_menu();
        self.shown.tip = None;
        self.cancel(Tick::Tip);
        self.focus = None;
        self.shown.menu = Some(Panel { what, monitor, from: rect(x, y, 0.0, 0.0) });
        self.dirty |= topic::VIEW;
        if !self.run.hands_off {
            if let Some(h) = self.screen(monitor).map(|s| s.input) {
                if wins::foreground() != h {
                    self.before = wins::foreground();
                    win::focus(h);
                }
            }
        }
    }
    /// Whether this is already open, in any of its variants.
    pub fn is_open(&self, w: &What, monitor: isize) -> bool {
        self.shown.panel.as_ref().is_some_and(|p| p.monitor == monitor && (p.what == *w || matches!((&p.what, w), (What::Quick(_), What::Quick(_)))))
    }

    // Things that happen to the user.

    fn notes(&mut self, e: notify::Event) {
        if self.to.notes.is_none() {
            // Read before they were switched off.
            return;
        }
        match e {
            notify::Event::Denied => {
                self.st.notes_denied = true;
                self.one_voice();
            }
            notify::Event::All(v, new) => {
                if std::mem::take(&mut self.st.notes_denied) {
                    self.one_voice();
                }
                self.st.notes = v;
                let ours = self.speaks_for_windows();
                if ours && self.st.notes.iter().any(|n| n.rings && new.contains(&n.id)) {
                    let _ = self.to.calls.send(calls::Cmd::Find);
                }
                // Pictures of people go when their messages do.
                let notes = &self.st.notes;
                self.st.icons.borrow_mut().retain(|k, _| k.strip_prefix(FACE).is_none_or(|p| notes.iter().any(|n| n.face.as_ref().is_some_and(|f| f.path == p))));
                let fresh: Vec<_> = self.st.notes.iter().filter(|n| new.contains(&n.id) && !(ours && n.rings) && !self.st.cfg.alerts.muted.contains(&n.aumid)).cloned().collect();
                for n in fresh.into_iter().rev() {
                    self.toast(n);
                }
            }
        }
        self.dirty |= topic::NOTES;
    }
    /// Every five minutes is enough for a battery.
    fn ask_devices(&mut self) {
        let often = match self.st.cfg.alerts.devices {
            Devices::Off => return,
            Devices::Low => 5,
            Devices::All => 1,
        };
        if !self.desk() && self.devices_at.is_none_or(|t| t.elapsed() > Duration::from_secs(often * 60 - 30)) {
            self.devices_at = Some(Instant::now());
            let _ = self.to.net.send(net::Cmd::Devices);
        }
    }
    fn devices(&mut self) {
        let how = self.st.cfg.alerts.devices;
        if self.st.net.bluetooth != Some(true) || how == Devices::Off {
            return self.devices.off();
        }
        let quiet = self.quiet() || self.game;
        let all: Vec<Seen> = self.st.net.devices.iter().map(|d| Seen { name: &d.name, connected: d.connected, battery: d.battery }).collect();
        for n in self.devices.look(&all, how == Devices::All, quiet) {
            match n {
                Device::Low(name, level) => self.say(&name, &format!("{}: {level} %", tr("Low battery"))),
                Device::Gone(name) => self.say(&name, tr("Not connected any more")),
                Device::Back(name) => self.say(&name, tr("Connected")),
            }
        }
    }
    pub fn quiet(&self) -> bool {
        self.st.cfg.alerts.do_not_disturb || self.st.timer.as_ref().is_some_and(|t| t.focus && t.paused.is_none())
    }
    /// Let the pill say something.
    pub fn toast(&mut self, n: notify::Note) {
        // The same thing said twice: by a program and by the phone, or as a balloon that Windows
        // turns into a notification.
        let text = format!("{}\n{}", n.title, n.body);
        let again = self.said.0 == text && self.said.1.elapsed() < Duration::from_secs(4);
        self.said = (text, Instant::now());
        if again || self.told_by_shot(&n.aumid) {
            return;
        }
        // The agents of T3 Code are told about by `agents`, which knows the thread.
        if self.st.cfg.alerts.agents != Agents::Off && self.st.t3().is_some_and(|a| a.id == self.st.sender(&n)) {
            return;
        }
        let secs = Duration::from_secs(self.st.cfg.alerts.seconds as u64);
        if self.st.cfg.alerts.codes {
            if let Some(d) = smooth_core::codes::find(&format!("{}\n{}", n.title, n.body)) {
                let from = if n.title.is_empty() { n.app.clone() } else { n.title.clone() };
                self.keep(StashKind::Code { code: d.clone(), from: from.clone() });
                self.st.code = Some(Code { digits: d, from, copied: false, until: Instant::now() + CODE });
                self.dirty |= topic::PILL;
                return;
            }
        }
        if self.st.cfg.alerts.in_pill && !self.quiet() {
            self.st.toast = Some(Toast { note: n, until: Instant::now() + secs, to: To::Sender });
            self.dirty |= topic::NOTES;
        }
    }
    /// A message of our own.
    pub fn say(&mut self, title: &str, body: &str) {
        if self.desk() {
            crate::uia::announce(self, &format!("{title} {body}"));
            return self.note(title, body);
        }
        let n = notify::Note { id: 0, app: smooth_core::APP.into(), aumid: String::new(), title: title.into(), body: body.into(), at: util::now(), face: None, link: None, rings: false };
        self.st.toast = Some(Toast { note: n, until: Instant::now() + Duration::from_secs(self.st.cfg.alerts.seconds as u64), to: To::Sender });
        crate::uia::announce(self, &format!("{title} {body}"));
        self.dirty |= topic::NOTES;
    }
    /// Whether the tray icons are shown in a panel, which has the keyboard. On the bar they leave it where it is.
    fn tray_in_panel(&self) -> bool {
        self.panel() == Some(&What::Quick(Quick::Main))
    }
    /// A tray app can only take focus for its menu if the foreground app grants it. Until the menu is gone the bar stays
    /// below it.
    pub fn begin_tray_menu(&mut self, input: isize, window: isize, pid: u32) {
        if pid == 0 || self.run.hands_off {
            return;
        }
        let panel = self.tray_in_panel();
        if panel && wins::foreground() != input {
            win::focus(input);
        }
        self.tray_menu = Some(TrayMenu { window, pid, input, focus: MenuFocus::Waiting });
        // On the bar nothing waits to be closed, so a slow program may take its time.
        self.later(Tick::TrayMenu, if panel { 500 } else { 3000 });
    }

    pub fn resume_tray_input(&mut self, input: isize) {
        if !self.run.hands_off && self.tray_in_panel() && self.tray_menu.as_ref().is_some_and(|menu| menu.input == input) && wins::foreground() != input {
            win::focus(input);
        }
    }

    /// Is the menu of a tray icon open, or about to be? The bar does not leave from under it.
    fn in_tray_menu(&self) -> bool {
        self.tray_menu.as_ref().is_some_and(|m| matches!(m.focus, MenuFocus::Waiting) || wins::menu_of(m.pid, |h| self.st.wins.iter().any(|w| w.hwnd == h)))
    }
    fn clear_tray_menu(&mut self) {
        self.tray_menu = None;
        self.cancel(Tick::TrayMenu);
    }

    fn tray_foreground(&mut self, settled: bool) {
        let Some(menu) = &mut self.tray_menu else { return };
        let front = wins::foreground();
        let foreground = if front == menu.input {
            Foreground::Panel
        } else if wins::pid(util::hwnd(front)) == menu.pid {
            Foreground::Owner
        } else {
            Foreground::Elsewhere
        };
        match menu.focus.change(foreground, settled, wins::exists(menu.window)) {
            tray_menu::Action::KeepWaiting => {}
            tray_menu::Action::TrackOwner => {
                menu.focus = MenuFocus::App;
                self.cancel(Tick::TrayMenu);
            }
            tray_menu::Action::WaitForExit => self.later(Tick::TrayMenu, 120),
            tray_menu::Action::Clear => self.clear_tray_menu(),
            tray_menu::Action::Close => self.close(false),
            tray_menu::Action::Restore => {
                let input = menu.input;
                self.clear_tray_menu();
                if self.tray_in_panel() {
                    win::focus(input);
                }
            }
        }
    }

    fn tray(&mut self, e: tray::Event) {
        match e {
            tray::Event::Icons(v) => {
                let mut icons = self.st.icons.borrow_mut();
                icons.retain(|k, _| !k.starts_with("tray:"));
                for (i, t) in v.iter().enumerate() {
                    let b = t.image.as_ref().map(|p| Bitmap::new(p.w, p.h, p.bgra.clone()));
                    icons.insert(format!("tray:{i}"), b);
                }
                drop(icons);
                self.st.tray = v;
                self.dirty |= topic::TRAY;
            }
            tray::Event::Balloon { hwnd, title, body } => {
                let exe = self.st.tray.iter().find(|i| i.hwnd == hwnd).and_then(|i| util::process_path(tray::owner_pid(i))).unwrap_or_default();
                let id = self.st.apps.iter().find(|a| a.target.eq_ignore_ascii_case(&exe)).map_or(exe, |a| a.id.clone());
                if !self.st.cfg.alerts.muted.contains(&id) {
                    let app = self.st.app_name(&id);
                    self.toast(notify::Note { id: 0, app, aumid: id, title, body, at: util::now(), face: None, link: None, rings: false });
                }
            }
        }
    }
    /// Say when a limit is nearly used up, and when it is back.
    fn limits(&mut self) {
        let now = util::now();
        let seats = usage::seats(&self.st.cfg.ai, &self.st.accounts);
        let mut news = vec![];
        for (p, seat) in self.st.accounts.iter().zip(seats) {
            for w in &p.windows {
                let is = w.current(now);
                let was = self.used_up.insert((p.id.clone(), w.label.clone(), w.length), is.used);
                if let Some(t) = was.and_then(|was| usage::turn(was, is.used)).filter(|_| seat != Seat::Hidden) {
                    news.push((p.name.clone(), t, is));
                }
            }
        }
        if self.st.cfg.ai.warn && !self.quiet() {
            for (name, t, w) in news {
                let what = crate::views::widgets::window_name(&w);
                let limit = |used| crate::views::bar::limit(&self.st.cfg.ai, used);
                match t {
                    Turn::NearlyOut if w.resets_at > now => self.say(
                        &format!("{name}: {}", tr("limit nearly used up")),
                        &format!("{what}: {}", smooth_core::i18n::listed(&limit(w.used), &tr("resets in {}").replace("{}", &smooth_core::i18n::span(w.resets_at - now)))),
                    ),
                    Turn::NearlyOut => self.say(&format!("{name}: {}", tr("limit nearly used up")), &format!("{what}: {}", limit(w.used))),
                    Turn::Fresh => self.say(&format!("{name}: {}", tr("limit is back")), &what),
                }
            }
        }
    }
    /// Agents have moved on. What matters most is told, unless the user is looking at T3 Code anyway.
    fn agents(&mut self, now: Option<Vec<Agent>>) {
        let was = std::mem::replace(&mut self.st.agents, now);
        self.dirty |= topic::APPS | topic::PILL;
        let (Some(was), Some(now)) = (was, &self.st.agents) else { return };
        let mut news = smooth_core::agents::news(&was, now);
        news.retain(|a| a.phase.wanted(self.st.cfg.alerts.agents));
        let Some(a) = news.into_iter().max_by_key(|a| (a.phase.waits(), a.phase == Phase::Failed)).cloned() else { return };
        let app = self.st.t3().map_or(String::new(), |a| a.id.clone());
        let looking = !app.is_empty() && self.st.owner.get(&self.st.active) == Some(&app);
        if looking || self.quiet() {
            return;
        }
        let body = [crate::views::bar::doing(a.phase), a.project.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
        self.say(&a.title, &body);
        if let Some(t) = &mut self.st.toast {
            (t.note.app, t.note.aumid, t.to) = ("T3 Code".into(), app, To::Thread(a.id));
        }
    }
    // New versions.

    /// The first moments of this copy. If it is an update, or one that had to be taken back, that is worth a word.
    fn arrived(&mut self) {
        let v = vault::own();
        if v.exists(kept::TIMER) {
            let t: KeptTimer = v.load(kept::TIMER).unwrap_or_default();
            if t.missed(util::now()) {
                self.say(if t.focus { tr("Focus is over") } else { tr("Time is up") }, &smooth_core::i18n::exact(t.total));
            }
            if let Some(ms) = t.now(util::now()) {
                let left = Duration::from_millis(ms as u64);
                self.st.timer = Some(Timer { total: t.total, ends: Instant::now() + left, paused: t.paused.then_some(left), focus: t.focus });
            }
            self.keep_timer();
        }
        let was = self.memory.clone();
        let own = Version::own();
        let news = self.memory.begin(own);
        if self.memory != was {
            crate::install::refresh(!std::mem::replace(&mut self.memory.manager, true));
            // Those in the other roles may still be the old ones.
            win::tell_others(Call::Restart, crate::desk::number(own));
            let _ = v.save(kept::UPDATE, &self.memory);
        }
        // Whoever has just updated may ask at once what is new. Otherwise there is no hurry, and maybe no network yet.
        self.after(Tick::Update, if news == Some(News::Updated) { 1000 } else { 40_000 });
        // By then the old copy has seen that this one is well.
        self.after(Tick::Clean, 40_000);
        let own = own.to_string();
        match news {
            Some(News::Updated) => self.say_update(&tr("Smooth is now {}").replace("{}", &own), tr("Click to see what is new")),
            Some(News::Failed(v)) => self.say_update(&tr("Smooth {} did not start").replace("{}", &v), &tr("So this is {} again").replace("{}", &own)),
            None => {}
        }
    }
    /// A word about a version; a click on it shows more.
    fn say_update(&mut self, title: &str, body: &str) {
        self.say(title, body);
        if let Some(t) = &mut self.st.toast {
            t.to = To::Update;
            t.until += Duration::from_secs(6);
        }
    }
    pub fn look_for_update(&mut self) {
        if !self.st.update.busy() {
            self.st.update.stage = Stage::Looking;
            self.dirty |= topic::UPDATE;
            crate::update::look(&self.link);
        }
    }
    fn newest(&mut self, a: Answer) {
        let u = &mut self.st.update;
        if u.busy() {
            return;
        }
        let asked = u.stage == Stage::Looking;
        u.stage = Stage::Rest;
        match a {
            Answer::Newest(r) => (u.release, u.looked) = (Some(r), Some(util::local_now())),
            Answer::Nothing => u.looked = Some(util::local_now()),
            Answer::Silence => {
                if asked {
                    u.stage = Stage::Failed(tr("GitHub does not answer").into());
                }
                self.later(Tick::Update, 30 * 60_000);
            }
        }
        self.dirty |= topic::UPDATE;
        if self.desk() {
            // It is to be seen in the window, and the bar tells about it by itself.
            return;
        }
        // Told once for each version, and not while somebody wants quiet. A later look tells it then.
        let Some(v) = self.st.update.newer().map(|r| r.version) else { return };
        let looking = asked || matches!(self.panel(), Some(What::Update));
        if (looking || !self.quiet() && !self.game) && self.memory.tell(v) {
            let _ = vault::own().save(kept::UPDATE, &self.memory);
            if looking {
                return;
            }
            self.say_update(&tr("Smooth {} is here").replace("{}", &v.to_string()), tr("Click to see what is new"));
        }
    }
    /// A timer goes on in the next copy, however this one ends.
    fn keep_timer(&self) {
        let v = vault::own();
        if let Some(t) = &self.st.timer {
            let t = KeptTimer { total: t.total, left: t.left().as_millis() as i64, at: util::now(), paused: t.paused.is_some(), focus: t.focus };
            let _ = v.save(kept::TIMER, &t);
        } else {
            v.remove(kept::TIMER);
        }
    }
    pub fn timer_changed(&mut self) {
        self.cancel(Tick::Second);
        self.keep_timer();
        self.dirty |= topic::TIMER;
    }

    fn timer_done(&mut self) {
        let Some(t) = self.st.timer.take() else { return };
        self.keep_timer();
        unsafe {
            let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK);
        }
        let len = smooth_core::i18n::exact(t.total);
        self.say(if t.focus { tr("Focus is over") } else { tr("Time is up") }, &len);
        self.dirty |= topic::TIMER;
    }

    // Settings and files.

    /// Change the settings and do whatever follows from the change.
    pub fn set(&mut self, f: impl FnOnce(&mut Config)) {
        let was = self.st.cfg.clone();
        f(&mut self.st.cfg);
        self.st.cfg.repair();
        let now = self.st.cfg.clone();
        if was == now {
            return;
        }
        self.unsaved.config = true;
        self.after(Tick::Save, 400);
        if was.clock != now.clock {
            if self.run.role == win::Role::Clock {
                self.clock_changed();
            }
            self.fill_fields();
        }
        if was.search != now.search {
            self.look_at_finder();
        }
        if was.battery != now.battery && self.run.role == Role::Battery {
            self.battery_changed();
        }
        // They read the settings themselves, so those have to be written first.
        self.due.extend(Role::COMPANIONS.into_iter().filter(|r| !r.wanted(&was)));
        self.due.retain(|r| r.wanted(&now) && *r != self.run.role);
        if self.run.role.wanted(&was) && !self.run.role.wanted(&now) {
            self.quit();
        }
        if was.look != now.look || was.general.language != now.general.language {
            if was.look.font != now.look.font {
                self.gfx.shared.set_family(&now.look.font);
            }
            self.look();
            if was.look.glass != now.look.glass {
                self.wallpaper();
            }
            self.after(Tick::Restyle, 25);
        }
        if was.general.size != now.general.size || was.bar.edge != now.bar.edge || was.bar.all_screens != now.bar.all_screens {
            if self.run.role.floats() {
                self.place_widget();
            } else if self.desk() {
                self.fit_window();
            } else {
                let open = self.shown.panel.clone();
                self.start_over();
                // Stay in the settings while trying things out.
                if let Some(p) = open {
                    self.open(p.what, Some(p.monitor), None);
                }
            }
        }
        let g = |c: &Config| {
            let g = &c.general;
            (g.replace_taskbar, g.win_key, g.alt_tab, g.media_keys, g.clips_key && c.feeds.clipboard, c.home.notifications, c.bar.reserve_space, c.bar.hide)
        };
        if g(&was) != g(&now) {
            self.take_over();
            self.look_around();
        }
        if !now.alerts.shots || !now.feeds.clipboard {
            self.drop_shot();
        }
        if was.weather.town != now.weather.town {
            self.st.weather = None;
            self.st.towns.clear();
            self.later(Tick::Weather, 0);
        }
        if was.feeds.calendars != now.feeds.calendars {
            self.st.events.clear();
            self.later(Tick::Calendars, 0);
        }
        if !self.desk() && now.reads_notifications() != self.to.notes.is_some() {
            self.to.notes = now.reads_notifications().then(|| notify::start(self.link.post(Msg::Notes)));
            self.st.notes.clear();
            self.st.notes_denied = false;
        }
        if was.alerts != now.alerts || was.home.notifications != now.home.notifications {
            self.one_voice();
        }
        if was.alerts.agents != now.alerts.agents {
            self.after(Tick::Agents, 0);
        }
        if was.ai != now.ai {
            self.after(Tick::Limits, 0);
        }
        if now.general.updates && !was.general.updates {
            self.look_for_update();
        }
        if was.feeds.github != now.feeds.github {
            self.st.github.clear();
            self.later(Tick::Github, 0);
        }
        if was.profiles != now.profiles || was.windows != now.windows || was.general.clock != now.general.clock {
            self.fill_fields();
            self.after(Tick::Profile, 0);
        }
        if was.profiles.now != now.profiles.now {
            // What is pinned to that bar stands in its order.
            let pins = self.st.pins().to_vec();
            smooth_core::tasks::pins_first(&mut self.st.order, &pins);
        }
        if was.bar.pins != now.bar.pins || was.bar.hidden_apps != now.bar.hidden_apps {
            self.windows();
        }
        if let Some(Panel { what: What::Folder(k), monitor, .. }) = &self.shown.panel {
            let monitor = *monitor;
            match now.bar.folder(k) {
                Some(_) => {}
                None if self.st.arranging => self.shake(monitor),
                None => self.close(true),
            }
        }
        if was.bar.pins != now.bar.pins || was.bar.start_pins != now.bar.start_pins {
            crate::search::pins_changed(&mut self.st);
        }
        if (was.bar.order != now.bar.order || was.bar.disk != now.bar.disk) && now.bar.order.contains(&Island::Disk) {
            self.later(Tick::Stats, 0);
        }
        if was.bar.icons != now.bar.icons || was.bar.magnify != now.bar.magnify || was.bar.icon_size != now.bar.icon_size {
            self.after(Tick::Restyle, 0);
        }
        // Arranged by hand from now on, or turned: this is how long everybody is.
        if let Some(b) = self.screens.first().filter(|_| !self.desk() && !self.run.role.floats()).and_then(|s| s.noted(&self.st)) {
            self.st.cfg.bar = b;
        }
        self.dirty = topic::ALL;
    }

    /// The settings say who finds the files. That can change whenever a program is started or ended, so it is looked up when somebody may see it.
    fn look_at_finder(&self) {
        if matches!(self.panel(), Some(What::Settings(_) | What::Manager(_))) && self.st.cfg.search.files {
            jobs::finder(&self.link, self.st.cfg.search.finder);
        }
    }
    /// Take over settings that are on the disk already.
    fn adopt(&mut self, c: Config) {
        if c == self.st.cfg {
            return;
        }
        let there = c.clone();
        let due = self.due.clone();
        self.set(|now| *now = c);
        // Whoever has switched it on starts it.
        self.due.retain(|r| due.contains(r));
        self.unsaved.config = self.st.cfg != there;
        self.fill_fields();
    }
    /// The floating clock and the floating clipboard are programs of their own. `shown`: all of it, even if it was folded when it
    /// was put away.
    pub fn start_beside(&mut self, r: Role, shown: bool) {
        let can = r != Role::Battery || self.st.battery.is_some();
        if can && r.wanted(&self.st.cfg) && !win::there(r) {
            let wish = std::mem::take(&mut self.alarms.wish).filter(|_| r == Role::Notes);
            let how: Vec<String> = r.flag().into_iter().chain(wish.or(shown.then_some(1)).map(|n| n.to_string())).collect();
            if let Err(e) = crate::deeds::spawn(&how) {
                self.say(tr("That did not work"), &e);
            }
        }
    }
    fn save_settings(&mut self) -> std::io::Result<()> {
        let (all, new) = self.ledger.push(vault::own(), &self.st.cfg)?;
        self.unsaved.config = false;
        self.adopt(all);
        if new {
            win::call_others(Call::Reload);
        }
        for r in std::mem::take(&mut self.due) {
            self.start_beside(r, true);
        }
        self.tell_mended();
        Ok(())
    }
    pub fn save(&mut self) {
        // The disk may be full or busy; what is not written yet is not forgotten.
        if self.unsaved.config {
            let _ = self.save_settings();
        }
        let (st, v) = (&self.st, vault::own());
        let mut u = std::mem::take(&mut self.unsaved);
        u.todos = u.todos && v.save(kept::TODOS, &st.todos).is_err();
        u.own = u.own && v.save(kept::EVENTS, &st.own).is_err();
        if u.stash {
            u.stash = v.save(kept::STASH, &st.stash).is_err();
            if !u.stash && st.cfg.board.show {
                self.tell_board();
            }
        }
        u.screen = u.screen && v.save(kept::SCREEN, &st.screen).is_err();
        self.unsaved = u;
        if self.unsaved.stickies {
            self.unsaved.stickies = !self.sync_notes();
        }
        if !self.unsaved.any() {
            self.told = false;
            return;
        }
        self.later(Tick::Save, 30_000);
        // What could not be read has been told already.
        if self.unread.is_empty() && !std::mem::replace(&mut self.told, true) {
            self.say(tr("Your changes could not be saved"), tr("The disk may be full. Smooth tries again."));
        }
    }
    /// What could not be read at the start may be free by now. What was added in the meantime stays.
    fn read_again(&mut self) {
        let v = vault::own();
        let (st, u) = (&mut self.st, &mut self.unsaved);
        let mut settings = None;
        self.unread.retain(|label| match *label {
            kept::SETTINGS => self.ledger.pull(v, &st.cfg).map(|c| settings = Some(c)).is_err(),
            kept::TODOS => v.load(label).map(|old: Vec<_>| (st.todos, u.todos) = ([old, std::mem::take(&mut st.todos)].concat(), true)).is_err(),
            kept::EVENTS => v.load(label).map(|old: Vec<_>| (st.own, u.own) = ([old, std::mem::take(&mut st.own)].concat(), true)).is_err(),
            kept::STASH => v.load(label).map(|old| (u.stash, _) = (true, st.stash.after(old))).is_err(),
            kept::SCREEN => v.load(label).map(|old| (u.screen, _) = (true, st.screen.after(old))).is_err(),
            // They are brought together below.
            kept::STICKIES => kept::stickies(v).is_err(),
            _ => false,
        });
        if self.run.role != Role::Manager {
            self.sync_notes();
        }
        if let Some(c) = settings {
            self.set(|now| *now = c);
        }
        self.dirty = topic::ALL;
        self.tell_mended();
        if self.unread.is_empty() {
            self.save();
            self.move_in();
        } else {
            self.after(Tick::Reread, 5000);
        }
    }

    pub fn quit(&mut self) {
        self.quit = true;
    }
    fn leave(&mut self) {
        self.screen_time();
        if self.desk() {
            self.commit_field();
            self.leave_window();
            if self.run.role.borrows() {
                self.look_after_lent(true);
            }
        } else {
            self.left_by_board();
            if self.for_good {
                // They would wait for the next bar, with what was copied on the screen.
                for r in Role::COMPANIONS.into_iter().chain(win::slips()) {
                    win::call(r, Call::Quit);
                }
            }
            self.look_after_lent(true);
            // By now somebody may have set the clock.
            self.keep_timer();
        }
        self.save();
        for _ in 0..3 {
            if self.unsaved.any() {
                std::thread::sleep(Duration::from_millis(400));
                self.save();
            }
        }
        if !self.desk() {
            audio::stop_listening();
            keys::stop();
            tray::stop();
        }
        if !self.run.trial && !self.desk() {
            icons::leave();
        }
        self.screens.clear();
        if !self.run.trial && !self.desk() {
            banners::show();
            taskbar::give_back(Duration::from_secs(2));
        }
        if self.unsaved.any() && !self.run.hands_off {
            crate::install::failed(&windows::core::Error::new(windows::Win32::Foundation::E_FAIL, tr("Your last changes could not be saved")));
        }
    }

    // For the parts of the program that live in other files.

    pub fn link_host(&self) -> isize {
        self.host
    }
    /// Whose keyboard it was before a panel took it, or 0.
    pub fn before(&self) -> isize {
        self.before
    }
}

/// Whose keyboard it was before a panel takes it. If it is one of our windows that has it, somebody else had it before that:
/// a panel is open already, or something was just started and has no window yet.
fn whose(front: isize, ours: bool, before: isize, passing: Option<isize>) -> isize {
    match (ours, before, passing) {
        (false, ..) => front,
        (true, 0, Some(p)) => p,
        (true, before, _) => before,
    }
}
/// Whether Smooth should step aside for a game.
/// While already stepped aside, keep hands off as long as a native Windows shell overlay (Start
/// menu, Search, Task View) holds foreground focus so a second `Win` press closes the native menu
/// instead of opening Smooth's bar and Start menu underneath it.
fn step_aside_game(enabled: bool, was_game: bool, covered: bool, front_is_game: bool, front_is_shell_overlay: bool) -> bool {
    enabled && (covered && front_is_game || was_game && front_is_shell_overlay)
}

/// Start the interface and stay in it until the end. Says whether to start again after that.
/// `pane`: for the window to manage it from, the page to begin with.
pub fn start(run: Run, pane: usize) -> Result<bool> {
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    // Animations need it for as long as the thread runs.
    let _queue =
        unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })? };
    // For dragging things onto the bar.
    unsafe { windows::Win32::System::Ole::OleInitialize(None)? };
    let mut a = App::new(run, pane)?;
    a.main_loop();
    Ok(a.again)
}

fn active_levels(listening: bool, playing: bool, incoming: [f32; os::audio::BANDS]) -> Option<[f32; os::audio::BANDS]> {
    (listening && playing).then_some(incoming)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyboard_goes_back_to_whoever_had_it() {
        assert_eq!(whose(5, false, 0, None), 5);
        assert_eq!(whose(5, false, 7, Some(9)), 5, "somebody has clicked there since");
        assert_eq!(whose(1, true, 7, None), 7, "from one panel to the next");
        assert_eq!(whose(1, true, 0, Some(9)), 9, "Win right after something was started");
        assert_eq!(whose(1, true, 0, None), 0);
    }
    #[test]
    fn step_aside_survives_native_start_menu_until_focus_leaves() {
        // Enter game mode when a fullscreen game covers a screen.
        assert!(step_aside_game(true, false, true, true, false));
        // Native Start opens over a borderless fullscreen game (still covered) -> stay stepped aside.
        assert!(step_aside_game(true, true, true, false, true));
        // Native Start opens after an exclusive fullscreen game minimizes (not covered) -> stay stepped aside.
        assert!(step_aside_game(true, true, false, false, true));
        // Focus leaves native Start for the desktop or a regular app -> exit game mode.
        assert!(!step_aside_game(true, true, false, false, false));
        assert!(!step_aside_game(true, true, true, false, false));
        // Native Start opened outside a game (or over a non-game fullscreen video) -> never enter game mode.
        assert!(!step_aside_game(true, false, false, false, true));
        assert!(!step_aside_game(true, false, true, false, true));
        // Disabling the setting exits game mode immediately even while native Start is open.
        assert!(!step_aside_game(false, true, true, true, false));
        assert!(!step_aside_game(false, true, true, false, true));
    }
    #[test]
    fn stale_levels_after_pause_are_ignored() {
        let live = [0.7, 0.5, 0.9, 0.4, 0.6];
        assert_eq!(active_levels(true, true, live), Some(live));
        assert_eq!(active_levels(false, false, live), None);
        assert_eq!(active_levels(true, false, live), None);
        assert_eq!(active_levels(false, true, live), None);
    }
    fn bat(percent: u8, charging: bool, plugged: bool, saver: bool, minutes: Option<u32>) -> power::Battery {
        power::Battery { percent, charging, plugged, saver, minutes }
    }

    #[test]
    fn power_source_changed_tracks_ac_saver_and_presence() {
        let dc = Some(bat(80, false, false, false, Some(240)));
        let ac = Some(bat(80, false, true, false, Some(240)));
        assert!(power_source_changed(dc, ac));
        assert!(power_source_changed(ac, dc));

        let dc_saver = Some(bat(80, false, false, true, Some(240)));
        assert!(power_source_changed(dc, dc_saver));
        assert!(power_source_changed(dc_saver, dc));

        assert!(power_source_changed(None, dc));
        assert!(power_source_changed(dc, None));
    }

    #[test]
    fn power_source_changed_ignores_level_charging_or_none() {
        let base = Some(bat(80, false, false, false, Some(240)));
        assert!(!power_source_changed(base, Some(bat(79, false, false, false, Some(240)))));
        assert!(!power_source_changed(base, Some(bat(80, false, false, false, Some(230)))));
        assert!(!power_source_changed(base, Some(bat(80, true, false, false, Some(240)))));
        assert!(!power_source_changed(base, Some(bat(81, true, false, false, None))));
        assert!(!power_source_changed(None, None));
    }
}
