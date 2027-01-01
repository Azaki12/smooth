//! Work done away from the interface: files, network, pictures. Each job sends its result back.
use crate::kept;
use crate::reading::Read;
use crate::sheet::Ready;
use smooth_core::agents::Agent;
use smooth_core::color::Color;
use smooth_core::config::FindWith;
use smooth_core::date::Date;
use smooth_core::feeds::{self, Town, Weather};
use smooth_core::ics::{self, Event};
use smooth_core::removal::Remove;
use smooth_core::rich::{Not, Rich};
use smooth_core::stash::{is_shot, Lost, Picture, StashKind};
use smooth_core::usage::{self, Plan};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use smooth_platform::util::{hwnd, thread, thread_for, to_local};
use smooth_platform::Post;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Everything that arrives from other threads.
pub enum Msg {
    Key(os::keys::Key),
    Track(Option<os::media::Track>),
    Players(Vec<os::media::Player>),
    Levels([f32; os::audio::BANDS]),
    Sound(os::audio::Sound),
    Net(os::net::Net),
    Screens(Vec<os::power::Screen>),
    Schemes((Option<os::power::Mode>, Vec<os::power::Plan>)),
    InUse(os::privacy::InUse),
    Desktops(os::desktops::Desktops),
    Notes(os::notify::Event),
    Calls(os::calls::Event),
    Tray(os::tray::Event),
    Windows(os::wins::Change),
    Stats(os::stats::Stats, Option<Vec<os::stats::Process>>),
    Copied(Copied),
    /// Something was copied that is too much to keep, or its looks are.
    Lost(Lost),
    /// The looks of a copied text, by the name they are kept under. `None`: there are none.
    Glance(String, Option<Ready>),
    /// Those of the snippet with that number that was opened.
    Opened(u64, String, Option<Ready>),
    /// Those of what was pasted into it.
    Laid(u64, Result<Ready, Not>),
    /// The pointer moves with something dragged out of the stash.
    Dragged,
    /// It has been let go; `true` when somebody took it.
    Taken(bool),
    Icon(String, Option<Pixels>),
    /// The id and the name of an app that is gone, or what went wrong.
    Uninstalled(String, String, Result<(), String>),
    Apps(Vec<os::apps::App>),
    /// Installed apps changed on this computer.
    AppsChanged,
    /// What is pinned to the Windows taskbar.
    Pins(Vec<smooth_core::tasks::Shortcut>),
    Name(String, String),
    Recent(Vec<(String, String)>),
    Files(String, Vec<os::files::Hit>),
    Finder(FindWith, os::files::Finder),
    // These come with what was asked for. By the time they arrive the user may want something else.
    Weather(Town, Option<Weather>),
    Towns(String, Vec<Town>),
    Events(Vec<String>, Vec<Event>),
    Github(String, Vec<(Date, u8, u32)>),
    Limits(Vec<Plan>, Found),
    Release(crate::update::Answer),
    /// How much of the new version is here, 0–1.
    Fetched(f32),
    /// It is in place, or what went wrong.
    Updated(Result<(), String>),
    /// The threads of T3 Code, if they could be read.
    Agents(Option<Vec<Agent>>),
    /// Pictures versions before 0.7 kept as plain files: where they were, and what they are called now.
    MovedIn(Vec<(String, String)>),
    /// A small picture of the desktop, its colour, and blurred ones for glass, by screen.
    Wallpaper(Pixels, Option<Color>, Vec<(isize, Pixels)>),
    Wallpapers(Vec<String>),
    /// What somebody wanted to open and Windows did not.
    NotOpened(String),
    ChosenIcon(String, String),
    /// The words in a picture: `None` if Windows cannot read here, an empty text if there are none.
    /// And whether the floating clipboard has asked.
    Words(Option<String>, bool),
    /// About the picture that is open to choose from its words, by the number it was opened with.
    Reader(u64, Read),
    /// The user has chosen a file for this, or none.
    Chosen(crate::state::Deed, Option<String>),
    /// This is done, or what went wrong.
    Done(crate::state::Deed, Result<(), String>),
    /// Who Windows says is there, and what was waiting for that.
    Known(crate::notes::Behind, os::hello::Answer),
    /// These pictures go on that note, by their names.
    Pinned {
        id: u32,
        names: Vec<String>,
        left: usize,
        bad: usize,
    },
    /// All notes are in a file, or are read from one, or what went wrong.
    NotesOut(Result<(bool, usize), String>),
    NotesIn(Result<Vec<smooth_core::stickies::Sticky>, String>),
    /// What starts with Windows, and what did not work.
    Startup(Vec<smooth_core::startup::Entry>, crate::startup::Troubles),
    /// The switches against what Windows does for its maker, and what did not work.
    Debloat(crate::debloat::Found, smooth_core::debloat::Troubles),
    /// An app of Windows is gone, or not.
    Removed(smooth_core::debloat::Extra, Result<(), String>),
    /// What Smooth remembers.
    Things(crate::deeds::Things),
    /// The version before this one, if it is still there.
    Before(Option<smooth_core::release::Version>),
    /// Colour under the pointer while picking; `true` when it was clicked.
    Picked(Option<(Color, i32, i32, bool)>),
}

/// A way back to the interface's thread, which it wakes up.
#[derive(Clone)]
pub struct Link {
    tx: Sender<Msg>,
    host: isize,
    woken: Arc<AtomicBool>,
}
impl Link {
    pub fn new(host: isize) -> (Link, Receiver<Msg>) {
        let (tx, rx) = channel();
        (Link { tx, host, woken: Default::default() }, rx)
    }
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        // One wake-up is enough for any number of messages.
        if !self.woken.swap(true, SeqCst) {
            unsafe {
                let _ = PostMessageW(Some(hwnd(self.host)), crate::win::WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
    /// Call before reading the messages.
    pub fn awake(&self) {
        self.woken.store(false, SeqCst);
    }
    pub fn post<T: 'static>(&self, wrap: fn(T) -> Msg) -> Post<T> {
        let me = Mutex::new(self.clone());
        Arc::new(move |v| me.lock().unwrap().send(wrap(v)))
    }
}

/// Loads pictures. Windows takes some 35 ms for one icon of a store app, hence several threads.
pub struct Loader(Sender<(String, Option<isize>)>);
impl Loader {
    pub fn new(link: &Link) -> Loader {
        let (tx, rx) = channel::<(String, Option<isize>)>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..4 {
            let (rx, link) = (rx.clone(), link.clone());
            thread("pictures", move || loop {
                let Ok((key, window)) = rx.lock().unwrap().recv() else { return };
                let p = crate::icons::load(&key, window);
                link.send(Msg::Icon(key, p));
            });
        }
        Loader(tx)
    }
    pub fn load(&self, key: String, window: Option<isize>) {
        let _ = self.0.send((key, window));
    }
}

pub struct Copied {
    pub kind: StashKind,
    pub picture: Option<Picture>,
    /// A small version of a screenshot, to show at once.
    pub small: Option<Pixels>,
    /// Under which name the looks of a text are kept, and how heavy they are.
    pub styled: String,
    pub looks: u64,
}

/// Looks somebody waits for. Reading them may take a while, and so may their pictures.
pub enum Looks {
    Glance(String),
    Open(u64, String),
    /// What the clipboard has, and the program it comes from.
    Lay(u64, String, String),
}
/// Reads them one after the other. What is only looked at waits for the rest, and the last one of those comes first.
pub fn looks(link: &Link) -> Sender<Looks> {
    let (tx, rx) = channel();
    let link = link.clone();
    thread_for("looks", DEEP, move || {
        let load = |id: &str| alive(|| crate::sheet::load(os::vault::own(), id).map(Ready::of));
        let mut all: Vec<Looks> = vec![];
        while let Ok(a) = rx.recv() {
            all.push(a);
            while !all.is_empty() {
                all.extend(rx.try_iter());
                let next = all.iter().position(|a| !matches!(a, Looks::Glance(_))).unwrap_or(all.len() - 1);
                link.send(match all.remove(next) {
                    Looks::Glance(id) => {
                        let r = load(&id);
                        Msg::Glance(id, r)
                    }
                    Looks::Open(n, id) => {
                        let r = load(&id);
                        Msg::Opened(n, id, r)
                    }
                    Looks::Lay(n, html, from) => Msg::Laid(n, alive(|| Some(crate::sheet::read(&html, &from).map(Ready::of))).unwrap_or(Err(Not::TooMuch))),
                });
            }
        }
    });
    tx
}
/// The looks of a text as they go to another program. Whoever asks has an answer of their own.
pub fn html(styled: String) -> Receiver<Option<String>> {
    let (tx, rx) = channel();
    thread_for("looks", DEEP, move || drop(tx.send(alive(|| crate::sheet::load(os::vault::own(), &styled).map(|r| r.html())))));
    rx
}
/// Kilobytes for a page with one thing inside the other many times.
const DEEP: usize = 4096;
/// One strange page costs only itself.
fn alive<T>(f: impl FnOnce() -> Option<T>) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok().flatten()
}

/// The state of the clipboard that was looked at last.
pub static SEEN: AtomicU32 = AtomicU32::new(0);
/// Reads what was copied, when told that something was. Programs may take their time to hand it over. What it is, and keeping it, is for
/// another thread: meanwhile the next may have been copied, and it would be gone.
pub fn clips(link: &Link) -> Sender<()> {
    let (tx, rx) = channel::<()>();
    let (host, link) = (link.host, link.clone());
    let (out, all) = sync_channel::<(os::clipboard::Clip, String, bool)>(8);
    thread("clipboard", move || {
        let mut sequence = 0;
        SEEN.store(os::clipboard::sequence(), SeqCst);
        while rx.recv().is_ok() {
            // Of several in a row only the last is still there.
            while rx.try_recv().is_ok() {}
            // What we copied ourselves is already where it belongs, and the floating clipboard tells about it.
            let owner = os::clipboard::owner();
            let ours = owner == host || owner != 0 && owner == crate::win::host_of(crate::win::Role::Board);
            // Asked first: the program may be gone once its picture has been read.
            let from = if ours { String::new() } else { os::clipboard::owner_program().unwrap_or_default() };
            let clip = if ours { None } else { alive(|| os::clipboard::read_changed(0, &mut sequence)) };
            SEEN.store(os::clipboard::sequence(), SeqCst);
            let Some(c) = clip else { continue };
            let shot = is_shot(&from, os::keys::since_snip());
            if out.send((c, from, shot)).is_err() {
                return;
            }
        }
    });
    thread_for("copied", DEEP, move || {
        for (c, from, shot) in all {
            if let Some(m) = alive(|| kept_clip(c, &from, shot, |m| link.send(m))) {
                link.send(Msg::Copied(m));
            }
        }
    });
    tx
}
/// What goes into the list. `None`: nothing of it.
fn kept_clip(c: os::clipboard::Clip, from: &str, shot: bool, tell: impl Fn(Msg)) -> Option<Copied> {
    use os::clipboard::Clip;
    let plain = |kind| Some(Copied { kind, picture: None, small: None, styled: String::new(), looks: 0 });
    match c {
        Clip::Text(t) if t.trim().is_empty() => None,
        Clip::Text(t) => plain(StashKind::Text(t)),
        Clip::Styled(t, html) => {
            let r = alive(|| Some(crate::sheet::read(&html, from))).unwrap_or(Err(Not::TooMuch));
            let kept = match r {
                // Nothing but letters, or something nobody sees.
                _ if t.trim().is_empty() => return None,
                Ok(r) => looks_kept(&r),
                Err(Not::Blank) if !html.is_empty() => Some(Default::default()),
                Err(_) => None,
            };
            if kept.is_none() {
                tell(Msg::Lost(Lost::Looks));
            }
            let (styled, looks) = kept.unwrap_or_default();
            Some(Copied { kind: StashKind::Text(t), picture: None, small: None, styled, looks })
        }
        Clip::Long => {
            tell(Msg::Lost(Lost::All));
            None
        }
        Clip::Files(f) => plain(StashKind::Files(f)),
        Clip::Image(p) => keep_picture(&p, None, shot),
        Clip::Png(b) => keep_picture(&os::image::decode(&b, 0).ok()?, Some(&b), shot),
    }
}
fn looks_kept(r: &Rich) -> Option<(String, u64)> {
    crate::sheet::keep(os::vault::own(), r)
}
/// The longer side of a picture that is looked at closely.
pub const BIG: u32 = 720;
/// Save a picture that was copied.
fn keep_picture(p: &Pixels, png: Option<&[u8]>, shot: bool) -> Option<Copied> {
    let made = if png.is_none() { os::image::png(p).ok()? } else { vec![] };
    let png = png.unwrap_or(&made);
    let id = crate::pictures::keep(os::vault::own(), p, png)?;
    let k = (BIG as f32 / p.w.max(p.h) as f32).min(1.0);
    Some(Copied {
        picture: Some(Picture { w: p.w, h: p.h, bytes: png.len() as u64, shot }),
        small: shot.then(|| p.shrink((p.w as f32 * k) as u32, (p.h as f32 * k) as u32)),
        kind: StashKind::Image(id),
        styled: String::new(),
        looks: 0,
    })
}

#[derive(Clone, Copy)]
pub struct StatsAsk {
    pub disks: bool,
    pub disk_activity: bool,
    pub gpu: bool,
    /// Also list the programs that take the most of this.
    pub top: Option<os::stats::By>,
}

/// Measures the computer when asked.
pub fn stats(link: &Link) -> Sender<StatsAsk> {
    let (tx, rx) = channel::<StatsAsk>();
    let link = link.clone();
    thread("stats", move || {
        let mut s = os::stats::Sampler::default();
        while let Ok(mut ask) = rx.recv() {
            while let Ok(next) = rx.try_recv() {
                ask = next;
            }
            let now = s.sample(ask.disks, ask.disk_activity, ask.gpu);
            let list = match ask.top {
                Some(m) => Some(s.top(6, m)),
                None => {
                    s.clear_top();
                    None
                }
            };
            link.send(Msg::Stats(now, list));
        }
    });
    tx
}

static APPS: AtomicU64 = AtomicU64::new(0);
pub fn apps(link: &Link) {
    let link = link.clone();
    let turn = APPS.fetch_add(1, SeqCst) + 1;
    thread("apps", move || {
        // Quick to read, so the bar does not wait for the list of apps to have its pins.
        link.send(Msg::Pins(os::apps::taskbar_pins()));
        let mut v = os::apps::installed();
        for g in os::apps::steam() {
            // Keep the Start shortcut and let the manifest supply the game folder.
            if let Some(a) = v.iter_mut().find(|a| smooth_core::tasks::same_steam_game(&a.id, &a.name, &g.id, &g.name)) {
                if a.id == g.id && a.place.is_empty() {
                    a.place = g.place;
                }
            } else {
                v.push(g);
            }
        }
        v.sort_by_key(|a| a.name.chars().flat_map(|c| smooth_core::search::fold(c).to_lowercase()).collect::<String>());
        // A newer scan has started in the meantime.
        if APPS.load(SeqCst) == turn {
            link.send(Msg::Apps(v));
        }
    });
}
/// Remove an app, and tell when it is gone. An uninstaller asks questions and starts others to do the
/// work, so what counts is the list of Windows. After ten minutes nobody waits any more.
pub fn uninstall(link: &Link, a: os::apps::App) {
    let link = link.clone();
    thread("uninstall", move || {
        let there = || match &a.remove {
            Remove::Entry(e) => os::apps::listed(e),
            Remove::Steam(_) => os::apps::steam().iter().any(|g| g.id == a.id),
            _ => false,
        };
        let done = match os::apps::uninstall(&a.remove) {
            Ok(false) => return,
            Ok(true) => {
                let mut turns = 0;
                while there() {
                    turns += 1;
                    if turns > 300 {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
                Ok(())
            }
            Err(e) => Err(e),
        };
        link.send(Msg::Uninstalled(a.id, a.name, done));
    });
}
pub fn describe(link: &Link, exe: String) {
    let link = link.clone();
    thread("name", move || {
        let name = os::wins::describe(&exe);
        link.send(Msg::Name(exe, name));
    });
}
pub fn recent(link: &Link) {
    let link = link.clone();
    thread("recent", move || link.send(Msg::Recent(os::apps::recent(6))));
}
pub fn wallpapers(link: &Link) {
    let link = link.clone();
    thread("wallpapers", move || link.send(Msg::Wallpapers(os::wallpaper::choices(60))));
}

/// Jobs of one kind, one after the other. A server may take its time, and meanwhile the clock asks again and the user changes
/// their mind. Of those that wait only the last one is still of interest.
struct Turn {
    last: AtomicU64,
    busy: Mutex<()>,
}
impl Turn {
    const fn new() -> Turn {
        Turn { last: AtomicU64::new(0), busy: Mutex::new(()) }
    }
    fn take(&'static self, name: &str, job: impl FnOnce() + Send + 'static) {
        let me = self.last.fetch_add(1, SeqCst) + 1;
        thread(name, move || {
            let _one = self.busy.lock().unwrap_or_else(|e| e.into_inner());
            if self.last.load(SeqCst) == me {
                job();
            }
        });
    }
}

/// Work of one kind that only one thread does, and only the last of what waits. There is no thread while there is nothing to do.
struct Latest<T> {
    waits: Mutex<(Option<T>, bool)>,
}
impl<T: Send + 'static> Latest<T> {
    const fn new() -> Latest<T> {
        Latest { waits: Mutex::new((None, false)) }
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, (Option<T>, bool)> {
        self.waits.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn give(&'static self, name: &str, job: T, work: fn(T)) {
        {
            let mut w = self.lock();
            w.0 = Some(job);
            if std::mem::replace(&mut w.1, true) {
                return;
            }
        }
        let busy = Busy(self);
        thread(name, move || busy.run(work));
    }
}
/// Whoever does that work. Should it end badly, or never begin, another one can.
struct Busy<T: 'static>(&'static Latest<T>);
impl<T: Send + 'static> Busy<T> {
    fn run(self, work: fn(T)) {
        loop {
            let mut w = self.0.lock();
            let Some(job) = w.0.take() else {
                // While nobody can put something there.
                w.1 = false;
                drop(w);
                return std::mem::forget(self);
            };
            drop(w);
            work(job);
        }
    }
}
impl<T> Drop for Busy<T> {
    fn drop(&mut self) {
        self.0.waits.lock().unwrap_or_else(|e| e.into_inner()).1 = false;
    }
}

static QUERY: AtomicU64 = AtomicU64::new(0);
/// Find files. What was asked before is called off.
pub fn files(link: &Link, query: String, with: FindWith) {
    static WAITS: Latest<(Link, String, FindWith, u64)> = Latest::new();
    WAITS.give("files", (link.clone(), query, with, QUERY.fetch_add(1, SeqCst) + 1), |(link, query, with, turn)| {
        // Something else may be typed in the meantime.
        os::files::search(&query, with == FindWith::Auto, || QUERY.load(SeqCst) == turn, |hits| link.send(Msg::Files(query.clone(), hits)));
    });
}
/// What was typed is no longer there.
pub fn no_files() {
    QUERY.fetch_add(1, SeqCst);
}
/// Who finds the files now, for the page that says so.
pub fn finder(link: &Link, with: FindWith) {
    let link = link.clone();
    thread("finder", move || link.send(Msg::Finder(with, os::files::finder(with == FindWith::Auto))));
}

pub fn weather(link: &Link, t: &Town) {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.3}&longitude={:.3}&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=7",
        t.lat, t.lon
    );
    let (link, t) = (link.clone(), t.clone());
    static TURN: Turn = Turn::new();
    TURN.take("weather", move || link.send(Msg::Weather(t, os::web::get(&url).ok().and_then(|j| feeds::weather(&j)))));
}
pub fn towns(link: &Link, name: &str) {
    let lang = feeds::tongue(name, smooth_core::i18n::language_code());
    let url = format!("https://geocoding-api.open-meteo.com/v1/search?count=6&language={lang}&name={}", smooth_core::search::encode(name));
    let (link, name) = (link.clone(), name.to_string());
    static TURN: Turn = Turn::new();
    TURN.take("towns", move || link.send(Msg::Towns(name, os::web::get(&url).map(|j| feeds::towns(&j, os::zone::key)).unwrap_or_default())));
}
/// Calendars from last year to next year; a calendar that cannot be fetched keeps its last copy.
pub fn calendars(link: &Link, urls: Vec<String>) {
    let link = link.clone();
    static TURN: Turn = Turn::new();
    TURN.take("calendars", move || {
        let today = Date::of(os::util::local_now());
        // Only the ones that are still wanted are kept.
        let was: Vec<(String, String)> = os::vault::own().load(kept::FEEDS).unwrap_or_default();
        let mut now = vec![];
        for u in &urls {
            let text = match os::web::get(u) {
                Ok(t) if t.contains("BEGIN:VCALENDAR") => t,
                _ => was.iter().find(|w| w.0 == *u).map(|w| w.1.clone()).unwrap_or_default(),
            };
            now.push((u.clone(), text));
        }
        if now != was {
            let _ = os::vault::own().save(kept::FEEDS, &now);
        }
        let zones = os::zone::known();
        let mut all: Vec<_> = now.iter().flat_map(|(_, text)| ics::events_with(text, today.add(-60), today.add(370), &to_local, &zones)).collect();
        all.sort_by_key(|e| e.start);
        link.send(Msg::Events(urls, all));
    });
}
pub fn github(link: &Link, user: &str) {
    if user.is_empty() || !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return;
    }
    let url = format!("https://github.com/users/{user}/contributions");
    let (link, user) = (link.clone(), user.to_string());
    static TURN: Turn = Turn::new();
    TURN.take("github", move || {
        if let Ok(t) = os::web::get(&url) {
            link.send(Msg::Github(user, feeds::contributions(&t)));
        }
    });
}

fn age(p: &std::path::Path) -> Option<i64> {
    Some(p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64)
}
/// What the search for limits came upon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// A change to local sign-in state can mean a different account.
    pub codex_since: Option<i64>,
    /// Accounts T3 Code knows; `None` when it is not on this PC.
    pub t3: Option<usize>,
    /// The Claude app writes its limits down here.
    pub claude: bool,
    /// Accounts in each source of one's own.
    pub own: Vec<usize>,
}

/// Where T3 Code keeps the state of its providers, one file for each.
fn t3_files() -> Option<Vec<PathBuf>> {
    let dir = std::fs::read_dir(os::agents::root()?.join("caches")).ok()?;
    let mut v: Vec<_> = dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    v.sort();
    Some(v)
}
pub fn agents(link: &Link) {
    let link = link.clone();
    thread("agents", move || {
        let rows = os::agents::root().and_then(|r| os::agents::read(&r));
        link.send(Msg::Agents(rows.map(|r| smooth_core::agents::agents(&r))));
    });
}
/// Reads the limits the tools left on this computer, and whatever else the settings name.
pub fn limits(link: &Link, cfg: &smooth_core::config::Ai) {
    let (link, cfg) = (link.clone(), cfg.clone());
    static TURN: Turn = Turn::new();
    TURN.take("limits", move || {
        let app = claude_app_file();
        // It starts Claude Code with a status line of its own, so ours is never told anything there.
        let orca = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("orca").join("orca-usage-readings.json")).and_then(|f| Some((age(&f)?, f)));
        let claude = app.is_some() || orca.is_some();
        let mut all = vec![];
        if cfg.claude {
            // What the status line command was told.
            let v = os::vault::own();
            all.extend(v.text(kept::CLAUDE).ok().flatten().and_then(|t| usage::claude(&t, v.written(kept::CLAUDE)?)));
            all.extend(app.and_then(claude_app));
            all.extend(orca.and_then(|(at, f)| usage::orca(&std::fs::read_to_string(f).ok()?, at, os::util::now())));
        }
        let home = cfg.codex.then(codex_home).flatten();
        let codex_since = home.as_ref().and_then(|p| age(&p.join("auth.json")));
        if let Some(home) = &home {
            all.extend(codex(home.join("sessions"), codex_since));
        }
        let files = t3_files();
        let mut t3: Vec<Plan> = files.iter().flatten().filter_map(|f| usage::t3(&std::fs::read_to_string(f).ok()?)).collect();
        // It reads all accounts together, so one that stayed behind was removed there.
        let newest = t3.iter().map(|p| p.seen).max().unwrap_or(0);
        t3.retain(|p| p.seen > newest - 86400);
        let mut found = Found { codex_since, t3: files.map(|_| t3.len()), claude, own: vec![] };
        if cfg.t3 {
            all.extend(t3);
        }
        for s in &cfg.sources {
            let own = match s.starts_with("https://") {
                true => usage::own(&fetched(s), s, os::util::now()),
                false => std::fs::read_to_string(s).map(|t| usage::own(&t, s, age(s.as_ref()).unwrap_or(0))).unwrap_or_default(),
            };
            found.own.push(own.len());
            all.extend(own);
        }
        all = usage::merge(all);
        // Claude and Codex first, accounts of one service together.
        let maker: Vec<String> = all.iter().map(|p| p.maker.clone()).collect();
        all.sort_by_key(|p| match p.id.as_str() {
            "claude" => 0,
            "codex" => 1,
            _ => 2 + maker.iter().position(|m| *m == p.maker).unwrap_or(0),
        });
        // A slow custom source may have kept this worker alive across an account switch.
        if home.as_ref().and_then(|p| age(&p.join("auth.json"))) == codex_since {
            link.send(Msg::Limits(all, found));
        }
    });
}
/// A page, asked for at most every five minutes.
fn fetched(url: &str) -> String {
    static KEPT: Mutex<Vec<(String, Instant, String)>> = Mutex::new(vec![]);
    if let Some(k) = KEPT.lock().unwrap().iter().find(|k| k.0 == url && k.1.elapsed().as_secs() < 290) {
        return k.2.clone();
    }
    let text = os::web::get(url).unwrap_or_default();
    let mut kept = KEPT.lock().unwrap();
    kept.retain(|k| k.0 != url);
    kept.push((url.into(), Instant::now(), text.clone()));
    text
}
type Dated = (std::time::SystemTime, PathBuf);
/// In the folder of the Claude app: there is one for each edition of it.
fn claude_app_file() -> Option<Dated> {
    const NAME: &str = "plan-usage-history.json";
    let dir = |v: &str| std::env::var_os(v).map(PathBuf::from);
    let editions = std::fs::read_dir(dir("LOCALAPPDATA")?.join("Claude-Data")).into_iter().flatten().flatten().map(|e| e.path());
    let files = editions.chain(dir("APPDATA").map(|d| d.join("Claude"))).map(|d| d.join(NAME));
    files.filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f))).max_by_key(|f| f.0)
}
fn claude_app(f: Dated) -> Option<Plan> {
    // It is written a few times an hour and looked at more often.
    static KEPT: Mutex<Option<(Dated, String)>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap();
    if kept.as_ref().is_none_or(|k| k.0 != f) {
        let text = std::fs::read_to_string(&f.1).ok()?;
        *kept = Some((f, text));
    }
    usage::claude_app(&kept.as_ref()?.1, os::util::now())
}
fn codex_home() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME").filter(|p| !p.is_empty()).map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".codex")))
}
fn codex(root: PathBuf, since: Option<i64>) -> Option<Plan> {
    use std::io::{Read, Seek, SeekFrom};
    // Year, month, day: the newest folders are the last ones by name.
    let newest = |p: &PathBuf| {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort();
        v.reverse();
        v
    };
    let days = newest(&root).into_iter().take(2).flat_map(|y| newest(&y).into_iter().take(2)).flat_map(|m| newest(&m).into_iter().take(4));
    let mut files: Vec<_> = days.take(6).flat_map(|d| newest(&d)).filter_map(|f| Some((age(&f)?, f))).collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files.truncate(5);
    usage::newest_codex(&files, since, |f| {
        // The limits are repeated all the time, so the end of the file is enough.
        let mut f = std::fs::File::open(f).ok()?;
        let len = f.metadata().ok()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(512 << 10))).ok()?;
        let mut b = vec![];
        f.read_to_end(&mut b).ok()?;
        Some(b)
    })
}

/// `screens`: the ones that need a blurred picture, as id, x, y, width, height.
pub fn wallpaper(link: &Link, main: (i32, i32), screens: Vec<(isize, i32, i32, i32, i32)>) {
    let link = link.clone();
    thread("wallpaper", move || {
        let small = os::wallpaper::pixels(&os::wallpaper::current(main.0, main.1), 320, 180);
        let accent = smooth_core::color::accent(&small.rgba());
        let blurred = screens
            .into_iter()
            .map(|(id, x, y, w, h)| {
                let mut p = os::wallpaper::pixels(&os::wallpaper::current(x + w / 2, y + h / 2), (w / 8).max(1) as u32, (h / 8).max(1) as u32);
                p.blur(9);
                (id, p)
            })
            .collect();
        link.send(Msg::Wallpaper(small, accent, blurred));
    });
}

/// Let the user choose a picture for an app.
/// Open what a button of the user stands for, never with more rights than they have.
pub fn press(link: &Link, name: String, does: smooth_core::buttons::Does, target: String) {
    use smooth_core::buttons::{command, expand, Does};
    let link = link.clone();
    thread("open", move || {
        let var = |n: &str| std::env::var(n).ok();
        let done = match does {
            Does::Command => {
                let (exe, args) = command(&target);
                os::util::run(&expand(&exe, var), &expand(&args, var), false)
            }
            Does::Path => os::util::open(&expand(&target, var)),
            _ => os::util::open(&target),
        };
        if !done {
            link.send(Msg::NotOpened(name));
        }
    });
}
pub fn choose_icon(link: &Link, id: String) {
    let link = link.clone();
    thread("icon", move || {
        if let Some(p) = crate::pick::file() {
            link.send(Msg::ChosenIcon(id, p));
        }
    });
}

fn to_read(path: &str) -> Option<Pixels> {
    match smooth_core::stash::own_picture(path) {
        true => crate::pictures::read(path).and_then(|b| os::image::decode_to_read(&b).ok()),
        false => os::image::load_to_read(path).ok(),
    }
}
/// What a picture that is to be shown in full may have: graphics cards take no longer ones, and not everything has to be there.
fn shown(w: u32, h: u32) -> (u32, u32) {
    const LONG: f64 = 16_000.0;
    const MOST: f64 = 24_000_000.0;
    let k = (LONG / w.max(h).max(1) as f64).min((MOST / (w as f64 * h as f64).max(1.0)).sqrt()).min(1.0);
    (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1))
}
/// Show a picture, and then where which words are in it. It is not sent anywhere either.
pub fn reader(link: &Link, turn: u64, path: String) {
    let link = link.clone();
    thread("reader", move || {
        let tell = |r| link.send(Msg::Reader(turn, r));
        let Some(p) = to_read(&path) else { return tell(Read::Picture(None)) };
        let (w, h) = shown(p.w, p.h);
        let look = if (w, h) == (p.w, p.h) { p.clone() } else { p.shrink(w, h) };
        tell(Read::Picture(Some((look, (p.w as f32, p.h as f32)))));
        tell(Read::Text(os::ocr::read(&p)));
    });
}
/// Read the words in a picture. It is not sent anywhere. `for_board`: the floating clipboard has asked.
pub fn words(link: &Link, path: String, for_board: bool) {
    let link = link.clone();
    thread("words", move || {
        // A picture that is gone has no words in it.
        link.send(Msg::Words(to_read(&path).map_or(Some(String::new()), |p| Some(os::ocr::read(&p)?.text())), for_board));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn of_what_waits_only_the_last_is_done_and_by_one_thread() {
        static WORK: Latest<u32> = Latest::new();
        static DONE: Mutex<Vec<u32>> = Mutex::new(vec![]);
        /// While somebody holds it nothing gets done.
        static GATE: Mutex<()> = Mutex::new(());
        let work = |n: u32| {
            DONE.lock().unwrap().push(n);
            drop(GATE.lock().unwrap());
            assert!(n != 20, "this one ends badly");
        };
        let until = |f: fn() -> bool| (0..3000).any(|_| f() || (std::thread::sleep(Duration::from_millis(10)), false).1);
        let held = GATE.lock().unwrap();
        WORK.give("test", 1, work);
        assert!(until(|| DONE.lock().unwrap().len() == 1));
        for n in 2..=20 {
            WORK.give("test", n, work);
        }
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(*DONE.lock().unwrap(), [1], "nobody else begins");
        drop(held);
        assert!(until(|| !WORK.lock().1));
        assert_eq!(*DONE.lock().unwrap(), [1, 20]);
        WORK.give("test", 21, work);
        assert!(until(|| !WORK.lock().1));
        assert_eq!(*DONE.lock().unwrap(), [1, 20, 21], "also after that");
    }
    #[test]
    fn a_picture_is_shown_as_large_as_a_graphics_card_takes_it() {
        assert_eq!(super::shown(3840, 2160), (3840, 2160));
        assert_eq!(super::shown(1000, 20_000), (800, 16_000));
        let (w, h) = super::shown(9000, 8000);
        assert!(w as u64 * h as u64 <= 24_000_000 && w > 5000);
        assert_eq!((super::shown(0, 0), super::shown(1, 100_000)), ((1, 1), (1, 16_000)));
    }
    #[test]
    fn one_bad_copy_costs_only_itself() {
        use os::clipboard::Clip;
        let told = std::cell::RefCell::new(vec![]);
        let keep = |c| kept_clip(c, "", false, |m| told.borrow_mut().push(matches!(m, Msg::Lost(Lost::All)))).map(|c| (c.kind, c.styled));
        let text = |t: &str| Some((StashKind::Text(t.into()), String::new()));
        assert_eq!((keep(Clip::Text(" a ".into())), keep(Clip::Text(" \n".into()))), (text(" a "), None));
        // Too many looks, and nothing that looks like anything.
        assert_eq!(keep(Clip::Styled("a".into(), String::new())), text("a"));
        assert_eq!(keep(Clip::Styled("b".into(), "<p> </p>".into())), text("b"));
        assert_eq!(keep(Clip::Styled(String::new(), "<img src='https://a.b/c'>".into())), None);
        assert!(keep(Clip::Long).is_none() && *told.borrow() == [false, true]);
        assert!(alive(|| -> Option<()> { panic!("a strange page") }).is_none());
    }
    #[test]
    fn looks_come_in_the_order_they_were_asked_for() {
        let (link, all) = Link::new(0);
        let to = looks(&link);
        for (n, html) in [(1, "<b>one</b>"), (2, "<p></p>"), (3, "three")] {
            to.send(Looks::Lay(n, html.into(), String::new())).unwrap();
        }
        let got: Vec<(u64, bool)> = (0..3).filter_map(|_| all.recv_timeout(Duration::from_secs(20)).ok()).filter_map(|m| if let Msg::Laid(n, r) = m { Some((n, r.is_ok())) } else { None }).collect();
        assert_eq!(got, [(1, true), (2, false), (3, true)]);
    }
    #[test]
    fn of_those_who_wait_only_the_last_gets_a_turn() {
        static TURN: Turn = Turn::new();
        let (tx, rx) = channel();
        let (go, wait) = channel::<()>();
        let first = tx.clone();
        TURN.take("a", move || {
            first.send(0).unwrap();
            let _ = wait.recv();
        });
        assert_eq!(rx.recv(), Ok(0));
        for n in 1..5 {
            let tx = tx.clone();
            TURN.take("a", move || tx.send(n).unwrap());
        }
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err(), "one at a time");
        drop((go, tx));
        assert_eq!(rx.iter().collect::<Vec<_>>(), [4]);
    }
}
