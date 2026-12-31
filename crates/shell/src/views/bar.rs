//! The bar: the islands and the pill at rest.
use super::side;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::{Painter, Shared};
use smooth_compose::Align;
use smooth_core::agents::Phase;
use smooth_core::buttons::{Button, Does};
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Ai, Count, Detail, DiskShows, Edge, Folder, Island, SearchShows};
use smooth_core::date::{countdown, minutes, Date};
use smooth_core::feeds::Sky;
use smooth_core::i18n::{listed, plural, span, tr, weekday_short};
use smooth_core::{rect, Rect};
use smooth_platform::desktops::Do;

pub const H: f32 = 40.0;
pub const PILL_H: f32 = 46.0;
pub const SLOT: f32 = 42.0;
/// The sprite of the mark, among those of the apps.
const START: &str = "start:";
/// The picture of a screenshot in the pill.
const SHOT_H: f32 = 34.0;
/// The box for the search, as long as the word in it allows.
const SEARCH: f32 = 164.0;
const SHOT_GAP: f32 = 6.0;
pub const SHOT_ROUND: f32 = 10.0;
pub const CODE_SIZE: (f32, f32) = (400.0, 196.0);

/// Lays things out from left to right. Without a painter it only measures.
struct Flow<'u, 'a, 'p> {
    ui: Option<&'u mut Ui<'a, 'p>>,
    sh: &'u Shared,
    c: Palette,
    x: f32,
    h: f32,
    fit: Fit,
}
/// How the content of an island takes the length it has.
#[derive(Clone, Copy, Default)]
pub struct Fit {
    /// What is left out: 0 is nothing, 2 all that can be.
    less: u8,
    /// What the part of it that can be longer or shorter has to make up for.
    spare: f32,
    /// How long all of it is to be, if somebody has said so.
    pub all: Option<f32>,
}
impl<'a, 'p> Flow<'_, 'a, 'p> {
    fn add(&mut self, w: f32, f: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        let r = rect(self.x, 0.0, w, self.h);
        if let Some(ui) = &mut self.ui {
            f(ui, r);
        }
        self.x += w;
    }
    fn gap(&mut self, w: f32) {
        self.x += w;
    }
    /// How long a part is that would like to be `w`, takes what is left over, and gives up to `least` for the others.
    fn flex(&mut self, w: f32, least: f32) -> f32 {
        let new = (w + self.fit.spare).max(least.min(w));
        self.fit.spare -= new - w;
        new
    }
    fn text(&mut self, s: &str, size: f32, weight: u16, col: Color) {
        self.sized(s, s, size, weight, col);
    }
    /// Text in the space `like` would take, so that the island does not twitch with every digit.
    fn sized(&mut self, s: &str, like: &str, size: f32, weight: u16, col: Color) {
        let w = self.sh.measure(s, size, weight, None).0.max(self.sh.measure(like, size, weight, None).0).ceil() + 1.0;
        self.add(w, |ui, r| ui.text(s, r, size, weight, col));
    }
    fn icon(&mut self, glyph: char, size: f32, col: Color) {
        self.add(size + 2.0, |ui, r| ui.p.icon(glyph, r, size, col));
    }
}

/// At a side of the screen everything stands above each other. What the pill says in passing still takes a line, over the windows.
fn upright(st: &State, i: Island) -> bool {
    st.cfg.bar.edge.upright() && !(i == Island::Pill && matches!(st.pill(), Pill::Toast | Pill::Call | Pill::Code | Pill::Volume | Pill::Shot))
}
pub fn size(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> (f32, f32) {
    size_to(st, sh, ctx, i, wish(st, i))
}
/// What the pill says in passing takes what it needs, and a button that is only a sign is as long as that.
fn pliable(st: &State, i: Island) -> bool {
    match i {
        Island::ShowDesktop => false,
        Island::Pill => !matches!(st.pill(), Pill::Toast | Pill::Call | Pill::Code | Pill::Volume | Pill::Shot),
        _ => true,
    }
}
/// How long somebody wants it.
pub fn wish(st: &State, i: Island) -> Option<f32> {
    st.cfg.bar.length(i).filter(|_| pliable(st, i))
}
/// The same with a length of `to` along the bar, or as close to it as what is on it allows.
pub fn size_to(st: &State, sh: &Shared, ctx: Ctx, i: Island, to: Option<f32>) -> (f32, f32) {
    if upright(st, i) {
        let (w, h) = side::size(st, sh, ctx, i, to);
        return (w, h.max(to.unwrap_or(0.0)));
    }
    let h = if i == Island::Pill { pill_height(st) } else { H };
    (fit(st, sh, ctx, i, to).1.max(to.unwrap_or(0.0)), h)
}
/// How the content of an island gets as long as `to`, and how long it is then: first a part of it gives way, then what matters least is left out.
fn fit(st: &State, sh: &Shared, ctx: Ctx, i: Island, to: Option<f32>) -> (Fit, f32) {
    let h = if i == Island::Pill { pill_height(st) } else { H };
    let long = |fit: Fit| {
        let mut f = Flow { ui: None, sh, c: st.pal, x: 0.0, h, fit };
        island(&mut f, st, ctx, i);
        f.x.ceil()
    };
    let Some(w) = to else { return (Fit::default(), long(Fit::default())) };
    let mut found = (Fit::default(), 0.0);
    for less in 0..3 {
        let plain = Fit { less, spare: 0.0, all: to };
        let fit = Fit { spare: w - long(plain), ..plain };
        found = (fit, long(fit));
        if found.1 <= w + 0.5 {
            break;
        }
    }
    found
}
/// The shortest and the usual length of an island, if it can be pulled to another one.
pub fn lengths(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> Option<(f32, f32)> {
    let along = |ctx, to| {
        let (w, h) = size_to(st, sh, ctx, i, to);
        if st.cfg.bar.edge.upright() {
            h
        } else {
            w
        }
    };
    let n = st.tasks_on(ctx.monitor).len();
    // Of the apps there is always the button for the others.
    let few = if i == Island::Apps { Ctx { apps: 0, ..ctx } } else { ctx };
    pliable(st, i).then(|| (along(few, Some(0.0)).max(smooth_core::config::Bar::SHORTEST), along(Ctx { apps: n, ..ctx }, None)))
}
pub fn pill_height(st: &State) -> f32 {
    match st.pill() {
        Pill::Toast | Pill::Call => 62.0,
        _ => PILL_H,
    }
}
pub fn draw(ui: &mut Ui, i: Island) {
    let (st, ctx, c, h) = (ui.st, ui.ctx, ui.c, ui.p.area().h);
    let sh = ui.p.shared();
    if let Some(whole) = whole(st, i) {
        let a = ui.p.area();
        let s = ui.spot(a, &whole.0, a.h.min(a.w).min(48.0) / 2.0, whole.1);
        s.alt = Act::Open(What::Menu(Menu::Bar));
        s.detail = detail(st, i);
        s.take = st.shot.map(|s| s.id).filter(|_| i == Island::Pill && st.pill() == Pill::Shot);
        // Without words on it, it says them when pointed at.
        s.tip = match i {
            Island::Ai if st.cfg.ai.detail == Detail::Rings => Some(s.detail.clone()),
            Island::ShowDesktop => Some(s.label.clone()),
            Island::Search if st.cfg.bar.search == SearchShows::Icon || upright(st, i) => Some(s.label.clone()),
            _ => None,
        };
    }
    if upright(st, i) {
        side::draw(ui, i);
    } else {
        let w = ui.p.area().w;
        let (fit, long) = fit(st, sh, ctx, i, wish(st, i).map(|_| w));
        // What is left over is on both sides of it.
        let x = if fit.all.is_some() { ((w - long) / 2.0).max(0.0).floor() } else { 0.0 };
        island(&mut Flow { ui: Some(ui), sh, c, x, h, fit }, st, ctx, i);
    }
    if st.arranging {
        let a = ui.p.area();
        if pliable(st, i) {
            // Where it can be pulled.
            let (w, h) = if st.cfg.bar.edge.upright() { (14.0, 3.0) } else { (3.0, 14.0) };
            for end in [0.0, 1.0] {
                let at = if h > w { (a.x + 5.0 + end * (a.w - 10.0), a.cy()) } else { (a.cx(), a.y + 5.0 + end * (a.h - 10.0)) };
                ui.p.fill(rect(at.0 - w / 2.0, at.1 - h / 2.0, w, h), 1.5, c.accent);
            }
        }
        ui.p.stroke(a.inset(1.0, 1.0), a.h.min(a.w).min(48.0) / 2.0 - 1.0, 1.5, c.accent);
    }
}

/// `C:`, or the folder it is in.
pub fn place(d: &smooth_platform::stats::Disk) -> String {
    if d.path.is_empty() {
        format!("{}:", d.letter)
    } else {
        d.path.trim_end_matches('\\').into()
    }
}
/// What the bar goes by. Without profiles there is only the way to make one.
pub fn profile_now(st: &State) -> String {
    st.cfg.profiles.now.map_or(tr("Profiles").into(), |id| st.profile_name(id))
}
/// The room for a button of one's own.
pub const OWN: f32 = 36.0;
/// The buttons, or the way to the first one.
pub fn own_buttons(st: &State) -> Vec<Option<&Button>> {
    let all = &st.cfg.bar.buttons;
    all.iter().map(Some).chain(all.is_empty().then_some(None)).collect()
}
/// What there is to see of one: its app or file, the letter of a website, or a sign for a command.
fn own_picture(ui: &Ui, b: &Button, r: Rect) {
    let q = r.center(22.0, 22.0);
    match b.does {
        _ if b.target.is_empty() => ui.p.icon(g::EDIT, r, 14.0, ui.c.dim),
        Does::App => ui.picture(&IconRef::App(b.target.clone()), q),
        Does::Path => ui.picture(&IconRef::File(b.target.clone()), q),
        Does::Link if b.target.starts_with("http") => letter(ui.p, &ui.c, &ui.st.button_name(b), q),
        Does::Link => ui.p.icon(g::LINK, r, 16.0, ui.c.text),
        Does::Command => ui.p.icon(g::CODE, r, 16.0, ui.c.text),
    }
}
pub fn own_button(ui: &mut Ui, r: Rect, b: Option<&Button>) {
    let q = r.center(34.0, 32.0);
    let (name, act, menu) = match b {
        Some(b) => {
            own_picture(ui, b, q);
            (ui.st.button_name(b), Act::Button(b.id), Menu::Button(b.id))
        }
        None => {
            ui.p.icon(g::ADD, q, 13.0, ui.c.dim);
            (tr("New button").into(), Act::Button(0), Menu::Bar)
        }
    };
    let s = ui.spot(q, &name, 11.0, act);
    s.alt = Act::Open(What::Menu(menu));
    s.tip = Some(name);
}
/// The room for a virtual desktop.
pub const PIP: f32 = 28.0;
/// More would take the bar. The one on show is always among them.
const PIPS: usize = 7;
/// Which ones have a place on the bar. `None` makes a new one, for somebody who has only one.
pub fn desktops_shown(st: &State) -> Vec<Option<usize>> {
    let (n, now) = (st.desktops.names.len(), st.desktops.now);
    let from = now.saturating_sub(PIPS / 2).min(n.saturating_sub(PIPS));
    (from..n.min(from + PIPS)).map(Some).chain((n == 1).then_some(None)).collect()
}
pub fn desktop_name(st: &State, n: usize) -> String {
    match st.desktops.names.get(n) {
        Some(name) if !name.is_empty() => name.clone(),
        _ => tr("Desktop {}").replace("{}", &(n + 1).to_string()),
    }
}
pub fn desktop(ui: &mut Ui, r: Rect, n: Option<usize>) {
    let (st, c) = (ui.st, ui.c);
    let q = r.center(24.0, 24.0);
    let Some(n) = n else {
        ui.p.icon(g::ADD, q, 11.0, c.dim);
        let s = ui.spot(q, tr("New desktop"), 8.0, Act::Desktop(Do::New));
        s.alt = Act::Open(What::Menu(Menu::Desktops));
        return s.tip = Some(tr("New desktop").into());
    };
    let on = n == st.desktops.now;
    ui.p.fill(q, 8.0, if on { c.accent } else { c.track });
    ui.center(&(n + 1).to_string(), q, 12.5, 600, if on { c.on_accent } else { c.dim });
    let name = desktop_name(st, n);
    let s = ui.spot(q, &name, 8.0, Act::Desktop(Do::Go(n)));
    s.alt = Act::Open(What::Menu(Menu::Desktops));
    s.tip = Some(name);
    s.role = Role::Radio(on);
}
/// A graphics card: there is no such sign among those of Windows.
pub fn gpu_sign(p: &mut Painter, r: Rect, col: Color) {
    let u = r.h / 13.0;
    let body = rect(r.x + 2.5 * u, r.y + 1.0 * u, r.w - 3.5 * u, 9.0 * u);
    p.stroke(body, 2.0 * u, 1.3 * u, col);
    p.ring(body.x + body.w * 0.36, body.cy(), 2.2 * u, 1.3 * u, 1.0, col, col);
    let x = body.x + body.w * 0.72;
    p.fill(rect(x, body.y + 2.6 * u, 1.3 * u, body.h - 5.2 * u), 0.6 * u, col);
    // The part that holds it, and the row of contacts.
    p.fill(rect(r.x, r.y, 1.3 * u, r.h), 0.6 * u, col);
    p.fill(rect(body.x + 2.0 * u, body.bottom() + 1.2 * u, body.w * 0.55, 1.3 * u), 0.6 * u, col);
}
/// What an island says, in words.
fn detail(st: &State, i: Island) -> String {
    let s = &st.stats;
    match i {
        Island::Memory if s.mem_total > 0 => listed(&percent(s.mem_used as f32 / s.mem_total as f32), &bytes(s.mem_used)),
        Island::Cpu => percent(s.cpu),
        Island::Gpu => percent(s.gpu()),
        Island::Disk => s.disk().map_or(String::new(), |d| match st.cfg.bar.disk {
            DiskShows::Free => format!("{} {}", place(d), tr("{} free").replace("{}", &bytes(d.free))),
            DiskShows::Activity => format!("{} {}", place(d), tr("{} active").replace("{}", &percent(d.busy))),
        }),
        Island::Network => listed(&format!("{} {}", tr("Download"), speed(s.down)), &format!("{} {}", tr("Upload"), speed(s.up))),
        Island::Ai => {
            let all: Vec<_> = on_bar(st).map(|(p, w)| format!("{} {}", p.name, about(st, p, &w))).collect();
            let what = if st.cfg.ai.count == Count::Left && !all.is_empty() { format!("{} ", tr("Left:")) } else { String::new() };
            what + &all.join(", ")
        }
        Island::ScreenTime => span(st.screen.total(Date::of(st.now))),
        _ => String::new(),
    }
}

/// Islands that are one big button: what they are called and what they open.
fn whole(st: &State, i: Island) -> Option<(String, Act)> {
    let w = |s: &'static str| Some((tr(s).to_string(), Act::Toggle(What::Widget(i))));
    match i {
        Island::Pill => Some(match st.pill() {
            Pill::Toast => {
                let t = st.toast.as_ref()?;
                (
                    format!("{}: {}. {}", t.note.app, t.note.title, t.note.body),
                    match &t.to {
                        To::Sender => Act::NoteOpen(t.note.id),
                        To::Thread(id) => Act::Agent(id.clone()),
                        To::Update => Act::Open(What::Update),
                        To::Stickies => Act::StickyGo(0),
                    },
                )
            }
            Pill::Call => {
                let c = st.ringing()?;
                (format!("{}: {}. {}", c.app, c.title, c.body), Act::CallOpen(c.key.clone()))
            }
            Pill::Agents => match st.busy_agents()[..] {
                [a] => (format!("{}: {}", a.title, doing(a.phase)), Act::Agent(a.id.clone())),
                _ => ("T3 Code".into(), st.t3().map_or(Act::Toggle(What::Home), |a| Act::App(a.id.clone()))),
            },
            Pill::Shot => (tr("Screenshot").into(), Act::Open(What::Shot)),
            Pill::Code => (format!("{}: {}", tr("Copy"), st.code.as_ref()?.digits), Act::CopyCode),
            Pill::Media => (st.track.as_ref().map(|t| format!("{} – {}", t.title, t.artist))?, Act::Toggle(What::Home)),
            _ => (tr("Home").to_string(), Act::Toggle(What::Home)),
        }),
        Island::Memory => w("Memory"),
        Island::Cpu => w("Processor"),
        Island::Gpu => w("Graphics card"),
        Island::Disk => w("Disks"),
        Island::Network => w("Network"),
        Island::Ai => w("AI limits"),
        Island::Github => w("GitHub"),
        Island::ScreenTime => w("Screen time"),
        Island::Wallpaper => w("Wallpaper"),
        Island::Profile => Some((profile_now(st), Act::Open(What::Menu(Menu::Profiles)))),
        Island::Search => Some((tr("Search").into(), Act::Toggle(What::Start))),
        Island::ShowDesktop => Some((super::settings::island_name(i).into(), Act::ShowDesktop)),
        Island::Status | Island::Apps | Island::Tray | Island::Desktops | Island::Buttons => None,
    }
}

/// The AI accounts on the bar, each with the limit that stands for it.
pub fn on_bar(st: &State) -> impl Iterator<Item = (&smooth_core::usage::Plan, smooth_core::usage::Window)> {
    let seats = smooth_core::usage::seats(&st.cfg.ai, &st.accounts);
    st.accounts.iter().zip(seats).filter(|x| x.1 == smooth_core::config::Seat::Bar).filter_map(|(p, _)| Some((p, p.main(st.cfg.ai.number, utc(st))?)))
}

/// The number of a limit, marked when it is only what it must have been when it started over.
pub fn about(st: &State, p: &smooth_core::usage::Plan, w: &smooth_core::usage::Window) -> String {
    format!("{}{}", if w.unsure(p.seen, utc(st)) { "~" } else { "" }, percent(st.cfg.ai.shown(w.used / 100.0)))
}
pub fn percent(v: f32) -> String {
    smooth_core::i18n::percent((v.clamp(0.0, 1.0) * 100.0).round() as u32)
}
pub fn load_color(c: &Palette, v: f32) -> Color {
    if v > 0.92 {
        c.bad
    } else if v > 0.8 {
        c.warn
    } else {
        c.accent
    }
}
/// The empty part next to it. That is all there is to see of a limit with nothing left, so it has to say so.
pub fn load_track(c: &Palette, v: f32) -> Color {
    if v > 0.8 {
        load_color(c, v).alpha(0.3)
    } else {
        c.track
    }
}
/// How far a limit is used, in words.
pub fn limit(ai: &Ai, used: f32) -> String {
    let p = percent(ai.shown(used / 100.0));
    match ai.count {
        Count::Left => tr("{} left").replace("{}", &p),
        Count::Used => p,
    }
}
pub fn speed(v: f64) -> String {
    format!("{}{}", bytes(v as u64), tr("/s"))
}

fn gauge(f: &mut Flow, v: f32, glyph: char) {
    let c = f.c;
    f.add(24.0, |ui, r| {
        ui.p.ring(r.cx(), r.cy(), 11.0, 2.4, v, load_color(&c, v), c.track);
        ui.p.icon(glyph, r, 10.0, c.dim);
    });
}

pub fn sky_glyph(s: Sky, day: bool) -> &'static str {
    match s {
        Sky::Clear if day => "☀️",
        Sky::Clear => "🌙",
        Sky::Partly if day => "⛅",
        Sky::Partly | Sky::Cloudy => "☁️",
        Sky::Fog => "🌫️",
        Sky::Rain => "🌧️",
        Sky::Snow => "🌨️",
        Sky::Storm => "⛈️",
    }
}
pub fn degrees(st: &State, t: f32) -> String {
    let t = if st.cfg.weather.units == smooth_core::config::Units::Fahrenheit { t * 1.8 + 32.0 } else { t };
    format!("{}°", t.round() as i32)
}
pub fn net_glyph(st: &State) -> char {
    let n = &st.net;
    if n.name.is_empty() {
        g::OFFLINE
    } else if n.wireless {
        g::WIFI[n.bars.min(4) as usize]
    } else {
        g::ETHERNET
    }
}
pub fn volume_glyph(st: &State) -> char {
    let s = &st.sound;
    match (s.volume * 100.0) as u32 {
        _ if s.muted => g::MUTE,
        0 => g::VOLUME[0],
        1..=33 => g::VOLUME[1],
        34..=66 => g::VOLUME[2],
        _ => g::VOLUME[3],
    }
}
pub fn battery_glyph(b: &smooth_platform::power::Battery) -> char {
    let i = (b.percent as usize + 5) / 10;
    if b.plugged {
        g::CHARGING[i.min(10)]
    } else {
        g::BATTERY[i.min(10)]
    }
}

pub fn pinned_tray(st: &State) -> impl Iterator<Item = usize> + '_ {
    st.cfg.bar.tray_pins.iter().filter_map(|key| st.tray.iter().position(|t| t.available() && t.pin_key == *key))
}

fn tray(f: &mut Flow, st: &State, ctx: Ctx) {
    let pins: Vec<_> = pinned_tray(st).collect();
    if pins.is_empty() {
        return;
    }
    let slots = f.fit.all.map_or(ctx.w * 0.18 / 32.0, |w| (w - 10.0) / 32.0).max(2.0) as usize;
    let visible = if pins.len() > slots { slots - 1 } else { pins.len() };
    f.gap(5.0);
    for &i in &pins[..visible] {
        f.add(32.0, |ui, r| super::quick::tray_icon(ui, i, r.center(32.0, 32.0)));
    }
    if visible < pins.len() {
        f.add(36.0, |ui, r| {
            let q = r.center(36.0, 32.0);
            ui.center(&format!("+{}", pins.len() - visible), q, 12.0, 600, ui.c.dim);
            ui.spot(q, tr("In the background"), 11.0, Act::Open(What::Quick(Quick::Main)));
        });
    }
    f.gap(5.0);
}

fn island(f: &mut Flow, st: &State, ctx: Ctx, i: Island) {
    let c = f.c;
    let day = Date::of(st.now);
    let less = f.fit.less;
    match i {
        Island::Pill => return pill(f, st),
        Island::Apps => return apps(f, st, ctx),
        Island::Tray => return tray(f, st, ctx),
        Island::Buttons => {
            f.gap(6.0);
            for b in own_buttons(st) {
                f.add(OWN, |ui, r| own_button(ui, r, b));
            }
            return f.gap(6.0);
        }
        Island::ShowDesktop => return f.add(H, |ui, r| ui.p.icon(g::SCREEN, r, 18.0, c.text)),
        Island::Search if st.cfg.bar.search == SearchShows::Icon || less > 0 => return f.add(H, |ui, r| ui.p.icon(g::SEARCH, r, 16.0, c.text)),
        Island::Search => {
            let from = f.x;
            f.gap(13.0);
            f.icon(g::SEARCH, 15.0, c.text);
            f.gap(9.0);
            f.text(tr("Search"), 13.0, 400, c.dim);
            // It looks like something to write in.
            let rest = f.flex((SEARCH - f.x + from).max(16.0), 16.0);
            return f.gap(rest);
        }
        Island::Desktops => {
            f.gap(7.0);
            for n in desktops_shown(st) {
                f.add(PIP, |ui, r| desktop(ui, r, n));
            }
            return f.gap(7.0);
        }
        Island::Status => {
            f.gap(6.0);
            let chunk = |f: &mut Flow, label: &str, detail: String, act: Act, draw: &mut dyn FnMut(&mut Flow)| {
                let from = f.x;
                // The clickable area goes under what is drawn, so reserve it first.
                f.gap(9.0);
                draw(f);
                f.gap(9.0);
                let r = rect(from, 4.0, f.x - from, f.h - 8.0);
                if let Some(ui) = &mut f.ui {
                    let s = ui.spot(r, label, 16.0, act);
                    s.alt = Act::Open(What::Menu(Menu::Bar));
                    s.detail = detail;
                }
            };
            if let Some(w) = st.weather.as_ref().filter(|_| less < 2) {
                chunk(f, tr("Weather"), degrees(st, w.temp), Act::Toggle(What::Weather), &mut |f| {
                    f.text(sky_glyph(w.sky, w.day), 14.0, 400, c.text);
                    f.gap(5.0);
                    f.text(&degrees(st, w.temp), 13.0, 600, c.text);
                });
            }
            let now = listed(if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name }, &percent(st.sound.volume));
            chunk(f, tr("Quick settings"), now, Act::Toggle(What::Quick(Quick::Main)), &mut |f| {
                if !st.in_use.microphone.is_empty() {
                    f.icon(g::MIC, 13.0, c.warn);
                    f.gap(7.0);
                }
                if !st.in_use.camera.is_empty() {
                    f.icon(g::CAMERA, 13.0, c.good);
                    f.gap(7.0);
                }
                f.icon(net_glyph(st), 15.0, if st.net.online { c.text } else { c.dim });
                f.gap(8.0);
                f.icon(volume_glyph(st), 15.0, if st.sound.muted { c.dim } else { c.text });
                if let Some(b) = &st.battery {
                    f.gap(8.0);
                    f.icon(battery_glyph(b), 17.0, if b.percent <= 10 && !b.plugged { c.bad } else { c.text });
                    if less == 0 {
                        f.gap(3.0);
                        f.sized(&smooth_core::i18n::percent(b.percent), "88%", 12.5, 400, c.dim);
                    }
                }
            });
            let now = smooth_core::i18n::long_date(day) + ", " + &st.clock(minutes(st.now));
            chunk(f, tr("Home"), now, Act::Toggle(What::Home), &mut |f| {
                if less == 0 {
                    f.text(&format!("{} {}", weekday_short(day.weekday()), day.d), 13.0, 400, c.dim);
                    f.gap(7.0);
                }
                f.sized(&st.clock(minutes(st.now)), &st.clock(20 * 60), 13.5, 600, c.text);
            });
            f.gap(6.0);
            return;
        }
        _ => {}
    }
    f.gap(10.0);
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            gauge(f, v, g::MEMORY);
            if less < 2 {
                f.gap(8.0);
                f.sized(&percent(v), "88%", 13.0, 600, c.text);
            }
            if less == 0 {
                f.gap(6.0);
                f.sized(&bytes(s.mem_used), &bytes(s.mem_total), 12.5, 400, c.dim);
            }
        }
        Island::Cpu | Island::Gpu => {
            let (v, all) = if i == Island::Cpu { (st.stats.cpu, &st.cpu) } else { (st.stats.gpu(), &st.gpu) };
            if i == Island::Cpu {
                f.icon(g::CPU, 15.0, c.dim);
            } else {
                f.add(18.0, |ui, r| gpu_sign(ui.p, r.center(18.0, 13.0), c.dim));
            }
            if less < 2 {
                f.gap(7.0);
                f.sized(&percent(v), "88%", 13.0, 600, c.text);
            }
            if less > 0 {
                return f.gap(14.0);
            }
            f.gap(8.0);
            let w = f.flex(52.0, 24.0);
            f.add(w, |ui, r| {
                let mut h: Vec<f32> = all.iter().copied().collect();
                while h.len() < 30 {
                    h.insert(0, 0.0);
                }
                ui.p.chart(rect(r.x, 11.0, r.w, r.h - 22.0), &h[h.len() - 30..], 1.6, load_color(&c, v), true);
            });
        }
        Island::Disk => {
            let d = st.stats.disk().cloned().unwrap_or_default();
            match st.cfg.bar.disk {
                DiskShows::Free => {
                    let v = if d.total > 0 { 1.0 - d.free as f32 / d.total as f32 } else { 0.0 };
                    gauge(f, v, g::DISK);
                    if less < 2 {
                        f.gap(8.0);
                        f.text(&bytes(d.free), 13.0, 600, c.text);
                    }
                    if less == 0 {
                        f.gap(5.0);
                        f.text(tr("free"), 12.5, 400, c.dim);
                    }
                }
                DiskShows::Activity => {
                    gauge(f, d.busy, g::DISK);
                    if less < 2 {
                        f.gap(8.0);
                        f.sized(&percent(d.busy), "88%", 13.0, 600, c.text);
                    }
                }
            }
        }
        Island::Network => {
            for (glyph, v) in [('↓', st.stats.down), ('↑', st.stats.up)].into_iter().take(if less > 0 { 1 } else { 2 }) {
                f.text(&glyph.to_string(), 13.0, 600, c.accent);
                f.gap(4.0);
                f.sized(&speed(v), "88.8 MB/s", 12.5, 400, c.text);
                f.gap(if glyph == '↓' { 8.0 } else { 0.0 });
            }
        }
        Island::Ai => {
            let mut any = false;
            let cfg = &st.cfg.ai;
            if (cfg.detail == Detail::Rings || less == 2) && on_bar(st).next().is_some() {
                // One small thing, quiet until a limit is nearly used up. The rest is a click away.
                f.x += (f.h - 24.0) / 2.0 - 10.0;
                f.add(24.0, |ui, r| {
                    for (i, (_, w)) in on_bar(st).take(3).enumerate() {
                        let v = w.used / 100.0;
                        ui.p.ring(r.cx(), r.cy(), 10.6 - 3.7 * i as f32, 2.3, cfg.shown(v), if v > 0.8 { load_color(&c, v) } else { c.dim }, load_track(&c, v));
                    }
                });
                f.x += (f.h - 24.0) / 2.0;
                return;
            }
            for (p, w) in on_bar(st) {
                let v = w.used / 100.0;
                let shown = cfg.shown(v);
                f.gap(if any { 12.0 } else { 0.0 });
                any = true;
                f.add(20.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 8.5, 3.0, shown, load_color(&c, v), load_track(&c, v)));
                f.gap(7.0);
                if cfg.detail == Detail::Names && less == 0 {
                    f.text(&p.name, 12.5, 400, c.dim);
                    f.gap(5.0);
                }
                f.sized(&about(st, p, &w), "88%", 13.0, 600, c.text);
            }
            if !any {
                f.icon(g::BOLT, 14.0, c.dim);
                if less == 0 {
                    f.gap(7.0);
                    f.text(tr("AI limits"), 12.5, 400, c.dim);
                }
            }
        }
        Island::Github => {
            let today = st.github.iter().find(|d| d.0 == day).map_or(0, |d| d.2);
            f.icon(g::CODE, 14.0, c.dim);
            f.gap(8.0);
            f.text(&today.to_string(), 13.0, 600, c.text);
            if less == 0 {
                f.gap(5.0);
                f.text(tr("today"), 12.5, 400, c.dim);
            }
            if less == 2 {
                return f.gap(14.0);
            }
            f.gap(9.0);
            for i in (0..7).rev() {
                let level = st.github.iter().find(|d| d.0 == day.add(-i)).map_or(0, |d| d.1);
                f.add(10.0, |ui, r| ui.p.fill(r.center(10.0, 10.0), 3.0, level_color(&c, level)));
                f.gap(if i > 0 { 3.0 } else { 0.0 });
            }
        }
        Island::ScreenTime => {
            for (id, _) in st.screen.top(day, [3, 1, 0][less as usize]) {
                f.add(20.0, |ui, r| ui.picture(&IconRef::App(id), r.center(20.0, 20.0)));
                f.gap(3.0);
            }
            f.gap(5.0);
            f.text(&span(st.screen.total(day)), 13.0, 600, c.text);
        }
        Island::Profile => {
            f.icon(g::SCREEN, 15.0, c.dim);
            f.gap(7.0);
            let name: String = profile_now(st).chars().take(18).collect();
            let w = f.sh.measure(&name, 13.0, 600, None).0.ceil() + 1.0;
            let w = f.flex(w, 24.0).min(w);
            f.add(w, |ui, r| ui.text(&name, r, 13.0, 600, c.text));
        }
        Island::Wallpaper => {
            f.x -= 5.0;
            let w = f.flex(74.0, 30.0);
            f.add(w, |ui, r| {
                let r = r.inset(0.0, 5.0);
                match &st.wallpaper {
                    Some(b) => ui.p.image(b, r, r.h / 2.0, 1.0),
                    None => ui.p.fill(r, r.h / 2.0, c.track),
                }
            });
            f.gap(5.0);
            return;
        }
        _ => {}
    }
    f.gap(14.0);
}

/// Seconds since 1970 in UTC; the state keeps local time.
pub fn utc(_: &State) -> i64 {
    smooth_platform::util::now()
}
pub fn level_color(c: &Palette, level: u8) -> Color {
    match level {
        0 => c.track,
        n => c.accent.alpha([0.35, 0.55, 0.78, 1.0][(n as usize - 1).min(3)]),
    }
}

/// The room for one app where there are `n` buttons on a length of `all`: with more room they stand further apart, but still as one row.
pub fn slot(n: usize, all: Option<f32>) -> f32 {
    all.map_or(SLOT, |w| ((w - 10.0) / n as f32).floor().clamp(SLOT, SLOT * 1.5))
}
fn apps(f: &mut Flow, st: &State, ctx: Ctx) {
    let tasks = st.tasks_on(ctx.monitor);
    let n = tasks.len().min(ctx.apps);
    let one = slot(1 + n + (n < tasks.len()) as usize, f.fit.all);
    f.gap(5.0);
    f.add(one, start_button);
    for t in &tasks[..n] {
        f.add(one, |ui, r| app_button(ui, r, t));
    }
    if n < tasks.len() {
        f.add(one, |ui, r| more_button(ui, r, &tasks[n..]));
    }
    f.gap(5.0);
}
pub fn start_button(ui: &mut Ui, r: Rect) {
    let icon = ui.st.cfg.bar.icon_size;
    let a = r.center(36.0, 32.0);
    ui.out.sprites.push(Sprite { key: START.into(), r: a.center(icon, icon), draw: Drawn::Mark, magnify: true });
    let s = ui.spot(a, tr("Start"), 11.0, Act::Toggle(What::Start));
    s.alt = Act::Open(What::Menu(Menu::Power));
    s.pic = Some(START.into());
}
/// The picture of an app or a folder, `o` of it to be seen. A letter stands for one that is still on its way.
pub fn picture(st: &State, id: &str, o: f32) -> Drawn {
    if Folder::is(id) {
        let apps = st.cfg.bar.folder(id).map_or(vec![], |f| f.apps.iter().filter(|a| !st.cfg.bar.hidden_apps.contains(a)).take(4).map(|a| picture(st, a, 1.0)).collect());
        return Drawn::Folder(apps, o);
    }
    match st.icon(st.cfg.bar.icons.get(id).map_or(id, |i| i)) {
        Some(b) => Drawn::Icon(b, o),
        None => Drawn::Letter(st.app_name(id)),
    }
}
pub fn app_button(ui: &mut Ui, r: Rect, t: &smooth_core::tasks::Task) {
    let (st, c, edge) = (ui.st, ui.c, ui.st.cfg.bar.edge);
    let size = st.cfg.bar.icon_size;
    let name = st.app_name(&t.id);
    let on = t.windows.contains(&st.active);
    let alert = st.alert(t);
    let open = if t.windows.is_empty() { String::new() } else { format!(", {}", plural(t.windows.len() as u64, "window", "windows")) };
    let pair = !st.arranging && st.cfg.bar.folder(&t.id).is_some_and(Folder::is_pair);
    let (act, menu) = match Folder::is(&t.id) {
        true if pair => (Act::Pair(t.id.clone()), Menu::Folder(t.id.clone())),
        true => (Act::Toggle(What::Folder(t.id.clone())), Menu::Folder(t.id.clone())),
        false => (Act::App(t.id.clone()), Menu::App(t.id.clone())),
    };
    if st.onto.as_ref() == Some(&t.id) {
        let q = r.center(40.0, 38.0);
        ui.p.fill(q, 12.0, c.accent.alpha(0.22));
        ui.p.stroke(q.inset(1.0, 1.0), 11.0, 1.8, c.accent);
    }
    let s = ui.spot(r.center(38.0, 34.0), &format!("{name}{open}"), 11.0, act);
    s.alt = Act::Open(What::Menu(menu));
    s.tip = Some(name);
    s.drag = Some(t.id.clone());
    s.pic = s.drag.clone();
    let icon = rect(r.cx() - size / 2.0, r.cy() - size / 2.0 - if edge.upright() { 0.0 } else { 1.0 }, size, size);
    // The one on the pointer only marks its place.
    let draw = picture(st, &t.id, if st.moving.as_ref() == Some(&t.id) { 0.3 } else { 1.0 });
    ui.out.sprites.push(Sprite { key: t.id.clone(), r: icon, draw, magnify: true });
    if !t.windows.is_empty() {
        let w = if on {
            16.0
        } else if t.windows.len() > 1 {
            9.0
        } else {
            4.0
        };
        let col = if alert {
            c.warn
        } else if on {
            c.accent
        } else {
            c.faint
        };
        // Below it, or between it and the edge of the screen.
        let at = match edge {
            Edge::Bottom | Edge::Top => rect(r.cx() - w / 2.0, r.bottom() - 6.0, w, 3.4),
            Edge::Left => rect(r.x + 3.5, r.cy() - w / 2.0, 3.4, w),
            Edge::Right => rect(r.right() - 6.9, r.cy() - w / 2.0, 3.4, w),
        };
        ui.out.sprites.push(Sprite { key: format!("dot:{}", t.id), r: at, draw: Drawn::Dot(col), magnify: false });
    }
}
/// For the apps that found no room.
pub fn more_button(ui: &mut Ui, r: Rect, rest: &[smooth_core::tasks::Task]) {
    let alert = rest.iter().any(|t| ui.st.alert(t));
    ui.p.icon(g::MORE, r, 16.0, if alert { ui.c.warn } else { ui.c.dim });
    ui.spot(r.center(36.0, 32.0), tr("More apps"), 11.0, Act::Toggle(What::Widget(Island::Apps)));
}

/// What an agent is up to.
pub fn doing(p: Phase) -> &'static str {
    match p {
        Phase::Question => tr("Waiting for your answer"),
        Phase::Approval => tr("Waiting for your permission"),
        Phase::Failed => tr("Stopped by an error"),
        Phase::Done => tr("Finished"),
        Phase::Working | Phase::Idle => tr("At work"),
    }
}
pub fn greeting(st: &State) -> String {
    let hello = match minutes(st.now) / 60 {
        5..=11 => tr("Good morning"),
        12..=17 => tr("Good afternoon"),
        18..=22 => tr("Good evening"),
        _ => tr("Good night"),
    };
    let name = if st.cfg.general.name.is_empty() { st.user.split(' ').next().unwrap_or("") } else { &st.cfg.general.name };
    if name.is_empty() {
        hello.into()
    } else {
        listed(hello, name)
    }
}
/// The colour of the album cover, if that is wanted and there is one.
pub fn music_color(st: &State) -> Color {
    st.cover.as_ref().and_then(|c| c.2).filter(|_| st.cfg.look.album_colour).unwrap_or(st.pal.accent)
}

/// Where the picture of a screenshot sits in the pill.
pub fn shot_place(st: &State) -> Option<Rect> {
    let p = st.stash.get(st.shot?.id)?.picture?;
    let w = (SHOT_H * p.w as f32 / p.h.max(1) as f32).clamp(SHOT_H, 64.0).round();
    Some(rect(SHOT_GAP, (PILL_H - SHOT_H) / 2.0, w, SHOT_H))
}

fn pill(f: &mut Flow, st: &State) {
    let c = f.c;
    match st.pill() {
        Pill::Idle => {
            f.gap(18.0);
            f.add(8.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 3.5, c.accent));
            if f.fit.less == 0 {
                f.gap(9.0);
                let hello = greeting(st);
                let w = f.sh.measure(&hello, 13.5, 600, None).0.ceil() + 1.0;
                let w = f.flex(w, 48.0).min(w);
                f.add(w, |ui, r| ui.text(&hello, r, 13.5, 600, c.text));
            }
            f.gap(if f.fit.less == 0 { 20.0 } else { 18.0 });
        }
        Pill::Agents => {
            let list = st.busy_agents();
            let Some(a) = list.first() else { return };
            let waits = a.phase.waits();
            f.gap(11.0);
            f.add(26.0, |ui, r| match st.t3() {
                Some(a) => ui.picture(&IconRef::App(a.id.clone()), r.center(26.0, 26.0)),
                None => ui.p.icon(g::CODE, r, 16.0, c.dim),
            });
            f.gap(10.0);
            let n = list.len() as u64;
            let title = match n {
                1 => a.title.clone(),
                _ if waits => plural(n, "agent waits for you", "agents wait for you"),
                _ => plural(n, "agent at work", "agents at work"),
            };
            let w = f.sh.measure(&title, 13.0, 600, None).0.ceil() + 2.0;
            let w = f.flex(w.clamp(60.0, 230.0), 48.0).min(w.max(60.0));
            f.add(w, |ui, r| {
                if n > 1 {
                    return ui.text(&title, r, 13.0, 600, if waits { c.warn } else { c.text });
                }
                ui.text(&title, rect(r.x, 6.0, r.w, 18.0), 13.0, 600, c.text);
                ui.text(doing(a.phase), rect(r.x, 23.0, r.w, 16.0), 11.5, 400, if waits { c.warn } else { c.dim });
            });
            f.gap(18.0);
        }
        Pill::Media => {
            let Some(t) = &st.track else { return };
            f.gap(8.0);
            f.add(30.0, |ui, r| {
                let r = r.center(30.0, 30.0);
                match &st.cover {
                    Some(k) => ui.p.image(&k.1, r, 9.0, 1.0),
                    None => ui.picture(&IconRef::App(t.app.clone()), r),
                }
            });
            f.gap(10.0);
            let w = f.sh.measure(&t.title, 13.0, 600, None).0.max(f.sh.measure(&t.artist, 11.5, 400, None).0).ceil() + 2.0;
            let shown = f.flex(w.clamp(60.0, 210.0), 48.0).min(w.max(60.0));
            f.add(shown, |ui, r| {
                let full = ui.p.measure(&t.title, 13.0, 600);
                let (title, artist) = if t.artist.is_empty() { (r, None) } else { (rect(r.x, 6.0, r.w, 18.0), Some(rect(r.x, 23.0, r.w, 16.0))) };
                let style = Ui::style(13.0, 600, c.text, Align::Left);
                if full > r.w && st.cfg.look.marquee && st.look.animations {
                    ui.out.marquee = Some((title, t.title.clone(), style));
                } else {
                    ui.p.text(&t.title, title, style);
                }
                if let Some(a) = artist {
                    ui.text(&t.artist, a, 11.5, 400, c.dim);
                }
            });
            f.gap(14.0);
            f.add(26.0, |ui, r| ui.out.wave = Some((r.center(26.0, 20.0), music_color(st))));
            f.gap(16.0);
        }
        Pill::Timer => {
            let Some(t) = &st.timer else { return };
            let left = t.left().as_secs_f32();
            f.gap(10.0);
            f.add(28.0, |ui, r| {
                ui.p.ring(r.cx(), r.cy(), 12.0, 3.0, left / t.total.max(1) as f32, c.accent, c.track);
                ui.p.icon(if t.focus { g::FOCUS } else { g::TIMER }, r, 11.0, c.dim);
            });
            f.gap(10.0);
            f.sized(&countdown(left.ceil() as i64), &countdown(t.total), 15.0, 600, c.text);
            f.gap(8.0);
            f.text(
                if t.paused.is_some() {
                    tr("Paused")
                } else if t.focus {
                    tr("Focus")
                } else {
                    tr("Timer")
                },
                12.5,
                400,
                c.dim,
            );
            f.gap(10.0);
            f.add(30.0, |ui, r| {
                let r = r.center(30.0, 30.0);
                let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
                ui.icon_button(r, gl, l, Act::TimerPause);
            });
            f.gap(8.0);
        }
        Pill::Toast => {
            let Some(Toast { note: n, to, .. }) = &st.toast else { return };
            f.gap(16.0);
            f.add(32.0, |ui, r| match smooth_core::color::Color::parse(&n.body) {
                _ if matches!(to, To::Stickies) => ui.p.icon(g::NOTE, r, 20.0, c.accent),
                _ if !n.aumid.is_empty() || n.face.is_some() => ui.sender(n, r.center(34.0, 34.0)),
                Some(picked) => ui.p.fill(r.center(30.0, 30.0), 9.0, picked),
                None if n.app == smooth_core::APP => super::welcome::mark(ui, r.center(26.0, 26.0)),
                None => ui.p.icon(g::BELL, r, 20.0, c.dim),
            });
            f.gap(13.0);
            let body = n.body.replace('\n', " · ");
            let w = f.sh.measure(&n.title, 13.5, 600, None).0.max(f.sh.measure(&body, 12.5, 400, None).0).clamp(150.0, 330.0).ceil() + 2.0;
            f.add(w, |ui, r| {
                ui.text(if n.title.is_empty() { &n.app } else { &n.title }, rect(r.x, 11.0, r.w, 20.0), 13.5, 600, c.text);
                ui.text(if body.is_empty() { &n.app } else { &body }, rect(r.x, 31.0, r.w, 18.0), 12.5, 400, c.dim);
            });
            f.gap(8.0);
            f.add(30.0, |ui, r| {
                ui.icon_button(r.center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
            });
            f.gap(12.0);
        }
        Pill::Call => {
            let Some(call) = st.ringing() else { return };
            f.gap(16.0);
            // The list knows who sent it, the banner only their name.
            let from = st.notes.iter().find(|n| n.rings && n.title == call.title && (!n.aumid.is_empty() || n.face.is_some()));
            f.add(32.0, |ui, r| match from {
                Some(n) => ui.sender(n, r.center(34.0, 34.0)),
                None => ui.p.icon(g::BELL, r, 20.0, c.accent),
            });
            f.gap(13.0);
            let title = if call.title.is_empty() { &call.app } else { &call.title };
            let body = if call.body.is_empty() || call.title.is_empty() { call.app.clone() } else { call.body.replace('\n', " · ") };
            let w = f.sh.measure(title, 13.5, 600, None).0.max(f.sh.measure(&body, 12.5, 400, None).0).clamp(110.0, 180.0).ceil() + 2.0;
            f.add(w, |ui, r| {
                ui.text(title, rect(r.x, 11.0, r.w, 20.0), 13.5, 600, c.text);
                ui.text(&body, rect(r.x, 31.0, r.w, 18.0), 12.5, 400, c.dim);
            });
            f.gap(12.0);
            let wide = |f: &Flow, l: &str| (f.sh.measure(l, 13.0, 600, None).0.ceil() + 26.0).clamp(56.0, 112.0);
            if let Some(now) = call.choices.get(call.chosen) {
                let w = wide(f, now) + 14.0;
                f.add(w, |ui, r| {
                    let r = r.center(r.w, 34.0);
                    let act = if call.choices.len() > 1 { Act::Open(What::Menu(Menu::Call(call.key.clone()))) } else { Act::None };
                    ui.p.stroke(r, 14.0, 1.0, c.line);
                    let mut q = r.inset(12.0, 0.0);
                    ui.p.icon(g::DOWN, q.cut_right(12.0), 10.0, c.dim);
                    ui.text(now, q, 13.0, 400, c.text);
                    ui.spot(r, now, 14.0, act);
                });
                f.gap(8.0);
            }
            for (n, label) in call.buttons.iter().enumerate() {
                let w = wide(f, label);
                f.add(w, |ui, r| {
                    let kind = if n == 0 { Kind::Primary } else { Kind::Normal };
                    ui.button(r.center(r.w, 34.0), None, label, kind, Act::CallPress(call.key.clone(), n));
                });
                f.gap(if n + 1 < call.buttons.len() { 6.0 } else { 14.0 });
            }
        }
        Pill::Shot => {
            let Some((shot, item, place)) = st.shot.and_then(|s| Some((s, st.stash.get(s.id)?, shot_place(st)?))) else { return };
            f.gap(SHOT_GAP);
            f.add(place.w, |ui, r| {
                let r = r.center(place.w, place.h);
                match item.face().and_then(|p| st.icon(&format!("{}{p}", crate::icons::BIG))) {
                    Some(b) if !shot.away => {
                        ui.p.image(&b, r, SHOT_ROUND, 1.0);
                        ui.p.stroke(r, SHOT_ROUND, 1.0, c.line);
                    }
                    // Its place, until it is there.
                    _ => ui.p.fill(r, SHOT_ROUND, c.track),
                }
            });
            f.gap(11.0);
            let (title, sub) = (tr("Screenshot"), tr("Drag it anywhere"));
            let w = f.sh.measure(title, 13.0, 600, None).0.max(f.sh.measure(sub, 11.5, 400, None).0).ceil() + 2.0;
            f.add(w, |ui, r| {
                ui.text(title, rect(r.x, 6.0, r.w, 18.0), 13.0, 600, c.text);
                ui.text(sub, rect(r.x, 23.0, r.w, 16.0), 11.5, 400, c.dim);
            });
            f.gap(20.0);
        }
        Pill::Code => {
            let Some(k) = &st.code else { return };
            f.gap(18.0);
            f.icon(g::KEY, 14.0, c.dim);
            f.gap(9.0);
            f.text(&spaced(&k.digits), 16.0, 600, c.text);
            f.gap(10.0);
            f.icon(if k.copied { g::CHECK } else { g::COPY }, 14.0, if k.copied { c.good } else { c.dim });
            f.gap(18.0);
        }
        Pill::Volume => {
            let v = if st.sound.muted { 0.0 } else { st.sound.volume };
            f.gap(16.0);
            f.icon(volume_glyph(st), 16.0, c.text);
            f.gap(12.0);
            f.add(130.0, |ui, r| {
                let b = rect(r.x, r.cy() - 3.0, r.w, 6.0);
                ui.p.fill(b, 3.0, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(if v > 0.0 { 6.0 } else { 0.0 }), b.h), 3.0, c.accent);
            });
            f.gap(12.0);
            f.sized(&percent(v), "100%", 13.0, 600, c.text);
            f.gap(16.0);
        }
        Pill::Next(Next { start, title, join }) => {
            let min = (start - st.now + 59) / 60;
            f.gap(16.0);
            f.icon(g::CALENDAR, 15.0, c.accent);
            f.gap(10.0);
            let all = f.sh.measure(&title, 13.0, 600, None).0.ceil() + 1.0;
            let w = f.flex(all.min(211.0), 48.0).min(all);
            f.add(w, |ui, r| ui.text(&title, r, 13.0, 600, c.text));
            f.gap(8.0);
            f.text(&if min > 0 { tr("in {}").replace("{}", &format!("{min} {}", tr("min"))) } else { tr("now").to_string() }, 12.5, 400, c.dim);
            if let Some(link) = join {
                f.gap(12.0);
                let w = f.sh.measure(tr("Join"), 13.0, 600, None).0.ceil() + 28.0;
                f.add(w, |ui, r| {
                    ui.button(r.center(w, 30.0), None, tr("Join"), Kind::Primary, Act::Join(link));
                });
                f.gap(9.0);
            } else {
                f.gap(18.0);
            }
        }
    }
}

/// `482913` → `482 913`.
pub fn spaced(d: &str) -> String {
    let n = d.chars().count();
    if n < 5 || d.contains(['-', ' ']) {
        return d.into();
    }
    d.chars().take(n / 2).chain([' ']).chain(d.chars().skip(n / 2)).collect()
}

/// A one-time code from a notification.
pub fn code(ui: &mut Ui) {
    let Some(k) = &ui.st.code else { return };
    let c = ui.c;
    let mut a = ui.p.area().inset(22.0, 20.0);
    let mut head = a.cut_top(22.0);
    ui.icon_button(head.cut_right(24.0), g::CLOSE, tr("Close"), Act::Close);
    ui.p.icon(g::KEY, head.cut_left(18.0), 14.0, c.dim);
    head.cut_left(8.0);
    ui.text(&tr("Code from {}").replace("{}", &k.from), head, 13.0, 400, c.dim);
    a.cut_top(16.0);
    let row = a.cut_top(60.0);
    let n = k.digits.chars().count();
    let half = if n >= 5 { n / 2 } else { n };
    let (w, gap, mid) = (((row.w - 16.0) / n as f32 - 6.0).min(48.0), 6.0, 14.0);
    let total = n as f32 * w + (n as f32 - 1.0) * gap + if half < n { mid - gap } else { 0.0 };
    let mut x = row.cx() - total / 2.0;
    for (i, ch) in k.digits.chars().enumerate() {
        let r = rect(x, row.y, w, row.h);
        ui.p.fill(r, 13.0, if k.copied { c.good.alpha(0.22) } else { c.card });
        ui.center(&ch.to_string(), r, 28.0, 600, if k.copied { c.good } else { c.text });
        x += w + if i + 1 == half { mid } else { gap };
    }
    let b = a.cut_bottom(38.0);
    let (gl, l) = if k.copied { (g::CHECK, tr("Copied")) } else { (g::COPY, tr("Copy")) };
    ui.button(b, Some(gl), l, if k.copied { Kind::Normal } else { Kind::Primary }, Act::CopyCode);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn show_desktop_is_a_button_without_a_panel() {
        let _english = crate::render::english();
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let st = State::new(Default::default(), look);
        assert!(matches!(whole(&st, Island::ShowDesktop), Some((_, Act::ShowDesktop))));
    }

    #[test]
    fn codes_are_split_in_half() {
        let _english = crate::render::english();
        assert_eq!(super::spaced("482913"), "482 913");
        assert_eq!(super::spaced("1234"), "1234");
        assert_eq!(super::spaced("AB-12-CD"), "AB-12-CD");
    }
    #[test]
    fn the_desktop_on_show_is_always_on_the_bar() {
        let mut st = crate::render::demo(true, None, None);
        let mut shown = |n: usize, now: usize| {
            st.desktops = smooth_platform::desktops::Desktops { names: vec![String::new(); n], now };
            desktops_shown(&st)
        };
        assert_eq!(shown(1, 0), [Some(0), None], "with one there is a way to a second");
        assert_eq!(shown(3, 1), [Some(0), Some(1), Some(2)]);
        for now in 0..20 {
            let v = shown(20, now);
            assert!(v.len() == PIPS && v.contains(&Some(now)));
        }
    }
    #[test]
    fn a_new_profile_has_a_name_that_is_free() {
        let _english = crate::render::english();
        let mut c = smooth_core::config::Config::default();
        let mut st = crate::render::demo(true, None, None);
        let mut names = vec![];
        for _ in 0..4 {
            st.cfg.profiles = c.profiles.clone();
            let Act::Set(change) = crate::views::settings::new_profile(&st) else { panic!() };
            change.0(&mut c);
            st.cfg.profiles = c.profiles.clone();
            names.push(profile_now(&st));
        }
        assert_eq!(names, ["Work", "Gaming", "At home", "Profile 5"]);
        assert_eq!((c.profiles.list.len(), st.profile_name(1)), (5, "Everyday".to_string()));
    }
}
