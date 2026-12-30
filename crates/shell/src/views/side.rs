//! The bar at the left or the right of the screen: the same islands, from the top to the bottom.
use super::bar::*;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Detail, DiskShows, Island};
use smooth_core::date::{countdown, minutes, Date};
use smooth_core::i18n::{span, tr, weekday_short};
use smooth_core::{rect, Rect};

/// How wide it is.
pub const W: f32 = 52.0;
/// The space text keeps from the sides, and how small it gets before it is cut off.
const PAD: f32 = 5.0;
const SMALL: f32 = 8.5;

/// Lays things out from the top to the bottom. Without a painter it only measures.
struct Column<'u, 'a, 'p> {
    ui: Option<&'u mut Ui<'a, 'p>>,
    sh: &'u Shared,
    c: Palette,
    y: f32,
    /// How long all of it is to be, if somebody has said so.
    all: Option<f32>,
}
impl<'a, 'p> Column<'_, 'a, 'p> {
    fn add(&mut self, h: f32, f: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        let r = rect(0.0, self.y, W, h);
        if let Some(ui) = &mut self.ui {
            f(ui, r);
        }
        self.y += h;
    }
    fn gap(&mut self, h: f32) {
        self.y += h;
    }
    /// A line in the middle, smaller if it is too long.
    fn text(&mut self, s: &str, size: f32, weight: u16, col: Color) {
        let room = W - 2.0 * PAD;
        let long = self.sh.measure(s, size, weight, None).0;
        let fits = if long > room { (size * room / long).max(SMALL) } else { size };
        self.add((size * 1.36).ceil(), |ui, r| ui.center(s, r.inset(2.0, 0.0), fits, weight, col));
    }
    fn icon(&mut self, glyph: char, size: f32, col: Color) {
        self.add(size + 4.0, |ui, r| ui.p.icon(glyph, r, size, col));
    }
    fn gauge(&mut self, v: f32, glyph: char) {
        let c = self.c;
        self.ring(v, |ui, r| ui.p.icon(glyph, r, 10.0, c.dim));
    }
    fn ring(&mut self, v: f32, sign: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        let c = self.c;
        self.add(26.0, |ui, r| {
            ui.p.ring(r.cx(), r.cy(), 11.5, 2.4, v, load_color(&c, v), c.track);
            sign(ui, r);
        });
        self.gap(3.0);
    }
    /// A part that can be clicked by itself.
    fn part(&mut self, label: &str, detail: String, act: Act, draw: impl FnOnce(&mut Self)) {
        let from = self.y;
        self.gap(8.0);
        draw(self);
        self.gap(8.0);
        let r = rect(4.0, from, W - 8.0, self.y - from);
        if let Some(ui) = &mut self.ui {
            let s = ui.spot(r, label, 16.0, act);
            s.alt = Act::Open(What::Menu(Menu::Bar));
            s.detail = detail;
        }
    }
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, i: Island, all: Option<f32>) -> (f32, f32) {
    let mut f = Column { ui: None, sh, c: st.pal, y: 0.0, all };
    island(&mut f, st, ctx, i);
    (W, f.y.ceil())
}
pub fn draw(ui: &mut Ui, i: Island) {
    let (st, ctx, c) = (ui.st, ui.ctx, ui.c);
    let sh = ui.p.shared();
    let h = ui.p.area().h;
    let all = wish(st, i).map(|_| h);
    // What is left over is on both sides of it.
    let y = all.map_or(0.0, |_| ((h - size(st, sh, ctx, i, all).1) / 2.0).max(0.0).floor());
    island(&mut Column { ui: Some(ui), sh, c, y, all }, st, ctx, i);
}

fn island(f: &mut Column, st: &State, ctx: Ctx, i: Island) {
    let c = f.c;
    let day = Date::of(st.now);
    match i {
        Island::Pill => return pill(f, st),
        Island::Apps => return apps(f, st, ctx),
        Island::Tray => return tray(f, st, ctx),
        Island::Buttons => {
            f.gap(7.0);
            for b in own_buttons(st) {
                f.add(OWN, |ui, r| own_button(ui, r, b));
            }
            return f.gap(7.0);
        }
        Island::ShowDesktop => return f.add(H, |ui, r| ui.p.icon(g::SCREEN, r, 18.0, c.text)),
        Island::Search => return f.add(H, |ui, r| ui.p.icon(g::SEARCH, r, 17.0, c.text)),
        Island::Desktops => {
            f.gap(9.0);
            for n in desktops_shown(st) {
                f.add(PIP, |ui, r| desktop(ui, r, n));
            }
            return f.gap(9.0);
        }
        Island::Status => return status(f, st),
        _ => {}
    }
    f.gap(9.0);
    let s = &st.stats;
    match i {
        Island::Memory => {
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            f.gauge(v, g::MEMORY);
            f.text(&percent(v), 12.0, 600, c.text);
        }
        Island::Cpu => {
            f.gauge(s.cpu, g::CPU);
            f.text(&percent(s.cpu), 12.0, 600, c.text);
        }
        Island::Gpu => {
            f.ring(s.gpu(), |ui, r| gpu_sign(ui.p, r.center(12.0, 8.7), c.dim));
            f.text(&percent(s.gpu()), 12.0, 600, c.text);
        }
        Island::Disk => {
            let d = s.disk().cloned().unwrap_or_default();
            match st.cfg.bar.disk {
                DiskShows::Free => {
                    f.gauge(if d.total > 0 { 1.0 - d.free as f32 / d.total as f32 } else { 0.0 }, g::DISK);
                    f.text(&bytes(d.free), 12.0, 600, c.text);
                }
                DiskShows::Activity => {
                    f.gauge(d.busy, g::DISK);
                    f.text(&percent(d.busy), 12.0, 600, c.text);
                }
            }
        }
        Island::Network => {
            for (glyph, v) in [("↓", s.down), ("↑", s.up)] {
                f.text(glyph, 12.0, 600, c.accent);
                f.text(&speed(v), 11.0, 400, c.text);
            }
        }
        Island::Ai => {
            let cfg = &st.cfg.ai;
            let all: Vec<_> = on_bar(st).take(3).collect();
            if all.is_empty() {
                f.icon(g::BOLT, 15.0, c.dim);
            } else if cfg.detail == Detail::Rings {
                f.add(26.0, |ui, r| {
                    for (i, (_, w)) in all.iter().enumerate() {
                        let v = w.used / 100.0;
                        ui.p.ring(r.cx(), r.cy(), 11.0 - 3.7 * i as f32, 2.3, cfg.shown(v), if v > 0.8 { load_color(&c, v) } else { c.dim }, load_track(&c, v));
                    }
                });
            } else {
                for (n, (p, w)) in all.iter().enumerate() {
                    let v = w.used / 100.0;
                    f.gap(if n > 0 { 7.0 } else { 0.0 });
                    f.add(22.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 8.5, 3.0, cfg.shown(v), load_color(&c, v), load_track(&c, v)));
                    if cfg.detail == Detail::Names {
                        f.text(&p.name, 10.5, 400, c.dim);
                    }
                    f.text(&about(st, p, w), 12.0, 600, c.text);
                }
            }
        }
        Island::Github => {
            f.icon(g::CODE, 14.0, c.dim);
            f.text(&st.github.iter().find(|d| d.0 == day).map_or(0, |d| d.2).to_string(), 13.0, 600, c.text);
            f.text(tr("today"), 10.5, 400, c.dim);
        }
        Island::ScreenTime => {
            for (id, _) in st.screen.top(day, 2) {
                f.add(24.0, |ui, r| ui.picture(&IconRef::App(id), r.center(20.0, 20.0)));
            }
            f.text(&span(st.screen.total(day)), 11.5, 600, c.text);
        }
        Island::Profile => {
            f.icon(g::SCREEN, 16.0, c.dim);
            // Only as much of the name as there is room for.
            let mut name = profile_now(st);
            while name.chars().count() > 1 && f.sh.measure(&name, 11.5, 600, None).0 > W - 8.0 {
                name.pop();
            }
            f.text(name.trim_end(), 11.5, 600, c.text);
        }
        Island::Wallpaper => {
            f.y -= 4.0;
            f.add(W - 10.0, |ui, r| {
                let r = r.inset(5.0, 0.0);
                match &st.wallpaper {
                    Some(b) => ui.p.image_fit(b, r, 1.0),
                    None => ui.p.fill(r, 18.0, c.track),
                }
            });
            return f.gap(5.0);
        }
        _ => {}
    }
    f.gap(9.0);
}

fn status(f: &mut Column, st: &State) {
    let c = f.c;
    let day = Date::of(st.now);
    f.gap(3.0);
    if let Some(w) = &st.weather {
        f.part(tr("Weather"), degrees(st, w.temp), Act::Toggle(What::Weather), |f| {
            f.text(sky_glyph(w.sky, w.day), 14.0, 400, c.text);
            f.text(&degrees(st, w.temp), 12.5, 600, c.text);
        });
    }
    let now = smooth_core::i18n::listed(if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name }, &percent(st.sound.volume));
    f.part(tr("Quick settings"), now, Act::Toggle(What::Quick(Quick::Main)), |f| {
        if !st.in_use.microphone.is_empty() {
            f.icon(g::MIC, 13.0, c.warn);
            f.gap(3.0);
        }
        if !st.in_use.camera.is_empty() {
            f.icon(g::CAMERA, 13.0, c.good);
            f.gap(3.0);
        }
        f.icon(net_glyph(st), 15.0, if st.net.online { c.text } else { c.dim });
        f.gap(3.0);
        f.icon(volume_glyph(st), 15.0, if st.sound.muted { c.dim } else { c.text });
        if let Some(b) = &st.battery {
            f.gap(3.0);
            f.icon(battery_glyph(b), 17.0, if b.percent <= 10 && !b.plugged { c.bad } else { c.text });
            f.text(&smooth_core::i18n::percent(b.percent), 11.0, 400, c.dim);
        }
    });
    let clock = st.clock(minutes(st.now));
    let now = smooth_core::i18n::long_date(day) + ", " + &clock;
    f.part(tr("Home"), now, Act::Toggle(What::Home), |f| {
        for part in clock.split_whitespace() {
            let digits = part.contains(|c: char| c.is_ascii_digit());
            f.text(part, if digits { 14.0 } else { 11.0 }, 600, if digits { c.text } else { c.dim });
        }
        f.gap(2.0);
        f.text(&format!("{} {}", weekday_short(day.weekday()), day.d), 11.0, 400, c.dim);
    });
    f.gap(3.0);
}

fn tray(f: &mut Column, st: &State, ctx: Ctx) {
    let pins: Vec<_> = pinned_tray(st).collect();
    if pins.is_empty() {
        return;
    }
    let slots = f.all.map_or(ctx.h * 0.18 / 32.0, |h| (h - 12.0) / 32.0).max(2.0) as usize;
    let visible = if pins.len() > slots { slots - 1 } else { pins.len() };
    f.gap(6.0);
    for &i in &pins[..visible] {
        f.add(32.0, |ui, r| super::quick::tray_icon(ui, i, r.center(32.0, 32.0)));
    }
    if visible < pins.len() {
        f.add(32.0, |ui, r| {
            let q = r.center(36.0, 32.0);
            ui.center(&format!("+{}", pins.len() - visible), q, 12.0, 600, ui.c.dim);
            ui.spot(q, tr("In the background"), 11.0, Act::Open(What::Quick(Quick::Main)));
        });
    }
    f.gap(6.0);
}

fn apps(f: &mut Column, st: &State, ctx: Ctx) {
    let tasks = st.tasks_on(ctx.monitor);
    let n = tasks.len().min(ctx.apps);
    let one = slot(1 + n + (n < tasks.len()) as usize, f.all);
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

fn pill(f: &mut Column, st: &State) {
    let c = f.c;
    match st.pill() {
        Pill::Agents => {
            let list = st.busy_agents();
            let waits = list.first().is_some_and(|a| a.phase.waits());
            f.gap(10.0);
            f.add(28.0, |ui, r| match st.t3() {
                Some(a) => ui.picture(&IconRef::App(a.id.clone()), r.center(26.0, 26.0)),
                None => ui.p.icon(g::CODE, r, 16.0, c.dim),
            });
            f.gap(2.0);
            f.text(&list.len().to_string(), 12.0, 600, if waits { c.warn } else { c.text });
            f.gap(8.0);
        }
        Pill::Media => {
            f.gap(9.0);
            f.add(34.0, |ui, r| {
                let r = r.center(34.0, 34.0);
                match (&st.cover, &st.track) {
                    (Some(k), _) => ui.p.image(&k.1, r, 10.0, 1.0),
                    (None, Some(t)) => ui.picture(&IconRef::App(t.app.clone()), r),
                    _ => {}
                }
            });
            f.gap(6.0);
            f.add(20.0, |ui, r| ui.out.wave = Some((r.center(26.0, 18.0), music_color(st))));
            f.gap(9.0);
        }
        Pill::Timer => {
            let Some(t) = &st.timer else { return };
            let left = t.left().as_secs_f32();
            f.gap(9.0);
            f.add(28.0, |ui, r| {
                ui.p.ring(r.cx(), r.cy(), 12.5, 3.0, left / t.total.max(1) as f32, c.accent, c.track);
                ui.p.icon(if t.focus { g::FOCUS } else { g::TIMER }, r, 11.0, c.dim);
            });
            f.gap(2.0);
            f.text(&countdown(left.ceil() as i64), 12.5, 600, c.text);
            f.add(28.0, |ui, r| {
                let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
                ui.icon_button(r.center(28.0, 28.0), gl, l, Act::TimerPause);
            });
            f.gap(7.0);
        }
        Pill::Next(Next { start, join, .. }) => {
            let min = (start - st.now + 59) / 60;
            f.gap(11.0);
            f.icon(g::CALENDAR, 16.0, c.accent);
            f.gap(2.0);
            f.text(&if min > 0 { format!("{min} {}", tr("min")) } else { tr("now").to_string() }, 11.5, 600, c.text);
            if let Some(link) = join {
                f.gap(4.0);
                f.add(30.0, |ui, r| {
                    let r = r.center(34.0, 30.0);
                    ui.button(r, Some(g::CALL), "", Kind::Primary, Act::Join(link)).tip = Some(tr("Join").into());
                    if let Some(s) = ui.out.spots.last_mut() {
                        s.label = tr("Join").into();
                    }
                });
            }
            f.gap(10.0);
        }
        // The others are not upright.
        _ => f.add(W, |ui, r| {
            ui.p.icon(g::HOME, r, 17.0, c.text);
            ui.p.circle(r.cx() + 11.0, r.y + 15.0, 3.0, c.accent);
        }),
    }
}
