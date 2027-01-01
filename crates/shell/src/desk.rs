//! The window to manage Smooth from. It is a copy of this program that stands next to the bar, or in for it: it shows the state
//! and changes the settings with the same means, but leaves the taskbar, the keys and the lists alone.
use crate::app::{App, Tick};
use crate::debloat::Do;
use crate::input::Grab;
use crate::jobs::Msg;
use crate::kept;
use crate::overlay::Overlay;
use crate::state::*;
use crate::views::{manager, topic};
use crate::win::{self, Call, Ev, Role};
use crate::{deeds, install, pick, render};
use smooth_core::config::{Config, Floating};
use smooth_core::debloat::Id;
use smooth_core::i18n::tr;
use smooth_core::layout::reachable;
use smooth_core::release::Version;
use smooth_core::stash::own_picture;
use smooth_core::Rect;
use smooth_platform::util::{self, Monitor};
use smooth_platform::{vault, wins};
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::{Error, Result};
use windows::Win32::Foundation::E_FAIL;

pub const TITLE: &str = "Smooth Manager";
/// What the window says something about, besides the settings.
const COUNTED: [&str; 5] = [kept::STASH, kept::TODOS, kept::EVENTS, kept::SCREEN, kept::CRASH];
/// How long something that is said stays.
const NOTICE: Duration = Duration::from_secs(7);

/// A version as a word between programs.
pub fn number(v: Version) -> usize {
    (v.0 as usize) << 32 | (v.1 as usize) << 16 | v.2 as usize
}

/// What an action of the bar means here, where there is none. `None`: nothing.
pub fn here(a: Act, role: Role) -> Option<Act> {
    Some(match a {
        Act::Open(What::Settings(p)) | Act::Toggle(What::Settings(p)) => Act::Open(What::Manager(Pane::page(p))),
        Act::Open(What::Update) | Act::Toggle(What::Update) => Act::Open(What::Manager(Pane::Updates)),
        // These the bar shows.
        Act::Open(What::Quick(Quick::Tray) | What::Customize | What::Snippet(_)) => a,
        Act::Fold(_) if !role.folds() => return None,
        Act::Unstretch if !role.floats() => return None,
        Act::Open(What::Menu(_) | What::Manager(_)) => a,
        Act::Open(_) | Act::Toggle(_) | Act::Close | Act::Quit => return None,
        a => a,
    })
}
/// The settings Smooth comes with. Having been welcomed is no setting, and Claude Code stays connected as it is.
pub fn reset(c: &mut Config) {
    let kept = (c.general.welcomed, c.ai.claude);
    *c = Config::default();
    (c.general.welcomed, c.ai.claude) = kept;
}

/// Whether the widget has something full screen above it. `front`: the window in front, whether that is on the same screen, and
/// whether it is full screen there. `was`: what was above it a moment ago, if that is still as large. Something in front on another
/// screen changes nothing here.
fn over(front: isize, here: bool, full: bool, was: Option<isize>) -> Option<isize> {
    match (here, full) {
        (true, true) => Some(front),
        (true, false) => was.filter(|w| *w == front),
        (false, _) => was,
    }
}

/// Whether what floats stays seen above something full screen: somebody has just asked for it there. It is that window alone,
/// until there is another one. `asked`: since when it is waited for, because the panel it was asked in is only closing.
fn wanted_above(full: Option<isize>, above: &mut (isize, Option<Instant>)) -> bool {
    const SOON: Duration = Duration::from_secs(5);
    let Some(w) = full else { return false };
    if above.1.take().is_some_and(|t| t.elapsed() < SOON) {
        above.0 = w;
    }
    above.0 == w
}

impl App {
    /// Something that another copy shows, or should be started for.
    pub fn elsewhere(&mut self, a: &Act) -> bool {
        match a {
            a if self.run.role == Role::Board && self.by_the_bar(a) => {}
            Act::Open(w @ (What::Quick(Quick::Tray) | What::Customize)) if self.desk() => {
                let call = if *w == What::Customize { Call::Customize } else { Call::Tray };
                if win::call(Role::Shell, call).is_none() {
                    self.say(tr("Smooth is stopped"), tr("You have the Windows taskbar"));
                }
            }
            Act::Open(What::Manager(p)) if self.run.role != Role::Manager => {
                if win::tell(Role::Manager, Call::Show, p.number()).is_none() {
                    if let Err(e) = deeds::spawn(&["--manager", &p.number().to_string()]) {
                        self.say(tr("That did not work"), &e);
                    }
                }
            }
            _ => return false,
        }
        true
    }
    pub fn desk(&self) -> bool {
        self.run.role.desk()
    }
    pub fn handle(&self) -> Option<isize> {
        self.screens.first().map(|s| s.input)
    }

    /// The window as if it were a screen. It keeps its number wherever it goes.
    fn as_screen(&self, h: isize) -> Option<Monitor> {
        let (x, y, w, h_px) = win::inside(h)?;
        Some(Monitor { id: self.st.main, name: String::new(), x, y, w, h: h_px, scale: win::scale(h), primary: true })
    }
    /// Make the window, where it was the last time if that place is still there.
    pub fn build_window(&mut self) -> Result<()> {
        let wrong = || Error::new(E_FAIL, "no screen");
        let all = util::monitors();
        let main = all.first().ok_or_else(wrong)?;
        let factor = self.st.cfg.general.size.factor();
        (self.st.main, self.st.monitor) = (main.id, main.id);
        self.st.desk.width = main.w as f32 / (main.scale * factor);
        let left = &self.left;
        let on = left.at.map(|(x, y)| util::monitor_at(x + 40, y + 40)).and_then(|id| all.iter().find(|m| m.id == id)).unwrap_or(main);
        let k = on.scale * factor;
        let (w, h) = left.size.map_or(manager::SIZE, |s| (s.0 as f32, s.1 as f32));
        let size = ((w * k).min(on.w as f32 * 0.96) as i32, (h * k).min(on.h as f32 * 0.88) as i32);
        let at = left.at.unwrap_or((on.x + (on.w - size.0) / 2, on.y + (on.h - size.1) * 2 / 5));
        let screens: Vec<_> = all.iter().map(|m| (m.x, m.y, m.w, m.h)).collect();
        // The frame needs some room too.
        let at = reachable(at, (size.0 + 16, size.1 + 60), &screens);
        let h = win::window(TITLE, at, size, on.scale)?;
        let made = self.as_screen(h).ok_or_else(wrong).and_then(|m| Overlay::window(&self.gfx, &self.st, &m, h));
        self.screens = vec![made.inspect_err(|_| win::destroy(h))?];
        self.least();
        self.sharp_icons();
        self.restyle();
        Ok(())
    }
    fn least(&self) {
        if let Some(s) = self.screens.first() {
            win::least(((manager::MIN.0 * s.scale) as i32, (manager::MIN.1 * s.scale) as i32), s.m.scale);
        }
    }
    /// The window is somewhere else, has another size, or everything in it has.
    pub fn fit_window(&mut self) {
        let Some(m) = self.handle().and_then(|h| self.as_screen(h)) else { return };
        let s = &mut self.screens[0];
        let (was, scale) = (s.m.clone(), s.scale);
        if s.fit(&self.st, &m).is_err() {
            // The device is gone; the next painting finds out.
            self.dirty = topic::ALL;
        }
        if s.scale != scale {
            self.least();
            self.sharp_icons();
            self.restyle();
        } else if (was.w, was.h) != (m.w, m.h) {
            self.dirty |= topic::VIEW;
        }
    }
    /// Put what floats on the screen its corner is on, or on the nearest one there is.
    fn build_floating(&mut self, at: (i32, i32)) -> Result<()> {
        let all = util::monitors();
        let id = util::monitor_at(at.0 - 20, at.1 + 20);
        let m = all.iter().find(|m| m.id == id).or(all.first()).ok_or_else(|| Error::new(E_FAIL, "no screen"))?;
        self.screens = vec![Overlay::bare(&self.gfx, &self.st, m)?];
        (self.st.main, self.st.monitor) = (m.id, m.id);
        if let Some(p) = &mut self.shown.panel {
            p.monitor = m.id;
        }
        self.over = None;
        (self.shown.menu, self.shown.tip, self.hover, self.pointer) = (None, None, None, None);
        self.sharp_icons();
        self.restyle();
        if self.run.role.notes() {
            self.screens.iter().for_each(|s| crate::drop::accept(s.input));
        }
        self.corner(at);
        self.set_level();
        Ok(())
    }
    fn corner(&mut self, at: (i32, i32)) {
        self.left.at = Some(at);
        if let Some(s) = self.screens.first() {
            self.st.desk.corner = s.desktop_point(at.0, at.1);
        }
        self.dirty |= topic::VIEW;
    }
    /// It has another place, maybe on another screen.
    fn go_to(&mut self, at: (i32, i32)) {
        let id = util::monitor_at(at.0 - 20, at.1 + 20);
        let there = self.screens.first().is_none_or(|s| s.m.id == id);
        if !there && self.build_floating(at).is_err() {
            self.after(Tick::Display, 500);
        }
        self.corner(at);
    }
    /// Above all other windows, or right above the desktop.
    fn set_level(&self) {
        let Some(s) = self.screens.first() else { return };
        if self.run.role == Role::Clock && !self.st.cfg.clock.above {
            win::sink([s.show, s.input]);
        } else {
            s.raise();
        }
    }
    /// It is to be seen above everything.
    fn stays(&self) -> bool {
        self.run.role == Role::Battery && self.st.cfg.battery.over
    }
    /// The settings of the battery are others now.
    pub fn battery_changed(&mut self) {
        self.dirty |= topic::VIEW;
        if let Some(s) = self.screens.first() {
            for h in [s.show, s.input] {
                win::visible(h, true);
            }
        }
        // Whether it is in the way is found out again.
        self.over = None;
        self.set_level();
        self.later(Tick::Desk, 0);
    }
    fn furnish_battery(&mut self) -> Result<()> {
        self.as_it_was(false);
        // Whoever starts it by hand wants to see it.
        self.set(|c| c.battery.show = true);
        self.look();
        self.place_widget();
        self.look_at_shell();
        self.wallpaper();
        self.at(Tick::Minute, Instant::now());
        self.open(What::Battery, None, None);
        Ok(())
    }
    /// The battery was taken out, or a dock with one in it is gone. The bar brings this back when there is one again.
    fn look_at_battery(&mut self) {
        const PATIENCE: Duration = Duration::from_secs(10);
        self.power();
        self.st.desk.flat = self.st.battery.is_none().then(|| self.st.desk.flat.unwrap_or_else(Instant::now));
        if self.st.desk.flat.is_some_and(|t| t.elapsed() > PATIENCE) {
            self.quit();
        }
    }
    /// Back to where it began.
    fn gather(&mut self) {
        (self.left.at, self.left.small, self.left.wide) = (None, None, None);
        self.place_widget();
        self.keep_place();
    }
    /// Where it was the last time, or beside an upper corner of the main screen: the clock on the left, the others on the right.
    pub fn place_widget(&mut self) {
        let role = self.run.role;
        let first = || {
            util::monitors().first().map_or((400, 100), |m| {
                let k = m.scale * self.st.cfg.general.size.factor();
                let right = m.x + m.w - (28.0 * m.scale) as i32;
                let (x, y) = match role {
                    Role::Clock => (m.x + (28.0 * m.scale + crate::views::clock::size(&self.st, &self.gfx.shared).0 * k) as i32, 40.0),
                    Role::Battery => (right, 40.0),
                    // Beside the small widget, if that is there, and not all in one place.
                    Role::Notes if win::there(Role::Board) => (right - (if win::there(Role::Widget) { (crate::views::gadget::W + 16.0) * k } else { 0.0 }) as i32, 152.0),
                    Role::Board | Role::Notes | Role::Slip(_) if win::there(Role::Widget) => (right - ((crate::views::gadget::W + 16.0) * k) as i32, 96.0),
                    _ => (right, 96.0),
                };
                (x, m.y + (y * m.scale) as i32)
            })
        };
        let at = self.left.at.unwrap_or_else(first);
        if self.build_floating(at).is_err() {
            self.after(Tick::Display, 2000);
        }
    }
    pub fn lift_widget(&mut self, n: usize, (x, y): (i32, i32)) {
        let s = &self.screens[n];
        let Some(r) = s.surface(crate::overlay::Slot::Sheet).map(|s| s.rect) else { return };
        let corner = (s.m.x + (r.right() * s.scale) as i32, s.m.y + (r.y * s.scale) as i32);
        self.close_menu();
        self.point(n, None);
        self.st.desk.held = true;
        self.grab = Grab::Gadget(corner.0 - x, corner.1 - y);
    }
    /// It follows the pointer, to another screen too.
    pub fn carry_widget(&mut self, corner: (i32, i32), pointer: (i32, i32)) {
        let id = util::monitor_at(pointer.0, pointer.1);
        if self.screens.first().is_some_and(|s| s.m.id != id) {
            let from = self.left.at;
            // Its corner may still be on the screen it comes from.
            if self.build_floating((pointer.0 + 20, pointer.1 - 20)).is_err() {
                self.left.at = from;
                return self.after(Tick::Display, 500);
            }
            win::capture(self.handle());
        }
        self.corner(corner);
    }
    /// Let go: this is its place from now on.
    pub fn put_widget(&mut self) {
        self.st.desk.held = false;
        let at = self.screens.first().and_then(|s| {
            let r = s.surface(crate::overlay::Slot::Sheet)?.rect;
            Some((s.m.x + (r.right() * s.scale).round() as i32, s.m.y + (r.y * s.scale).round() as i32))
        });
        if let Some(at) = at {
            self.corner(at);
        }
        self.left.moved();
        self.keep_place();
    }
    /// By which edges it is pulled at that point of the screen: the left one, and the lower one.
    pub fn edge_at(&self, x: f32, y: f32) -> Option<(bool, bool)> {
        let r = self.screens.first()?.surface(crate::overlay::Slot::Sheet)?.rect;
        let (clock, battery) = (self.run.role == Role::Clock, self.run.role == Role::Battery);
        if self.st.desk.folded || self.shown.menu.is_some() || clock && self.st.cfg.clock.through || battery && self.st.cfg.battery.through {
            return None;
        }
        edges(r, self.st.desk.zoom(), x, y)
    }
    pub fn show_edge(&self, x: f32, y: f32, writes: bool) {
        win::cursor(match self.edge_at(x, y) {
            Some((true, true)) => win::Cursor::Corner,
            // A clock grows as a whole, whichever edge it is pulled by.
            Some((true, false)) => win::Cursor::Wide,
            Some((false, _)) => win::Cursor::Tall,
            None if writes => win::Cursor::Text,
            None => win::Cursor::Arrow,
        });
    }
    pub fn take_edge(&mut self, n: usize, edges: (bool, bool), (x, y): (i32, i32)) {
        let s = &self.screens[n];
        let Some(r) = s.surface(crate::overlay::Slot::Sheet).map(|s| s.rect) else { return };
        let edge = (s.m.x + (r.x * s.scale).round() as i32, s.m.y + (r.bottom() * s.scale).round() as i32);
        // What hangs at the side of the screen may be elsewhere than where it was put.
        self.left.at = Some((s.m.x + (r.right() * s.scale).round() as i32, s.m.y + (r.y * s.scale).round() as i32));
        self.st.desk.held = true;
        self.grab = Grab::Stretch(edges, (edge.0 - x, edge.1 - y));
    }
    /// The edges of it are at the pointer, less what they were away from it when it was taken.
    pub fn stretch(&mut self, (left, down): (bool, bool), at: (i32, i32)) {
        let (Some(s), Some(corner)) = (self.screens.first(), self.left.at) else { return };
        // Not as it is on the screen: that may be a moment behind.
        let (k, one) = (s.scale, s.scale / self.st.desk.zoom());
        let (w, h) = ((corner.0 - at.0) as f32, (at.1 - corner.1) as f32);
        let near = |v: f32, (lo, hi): (f32, f32)| (v.clamp(lo, hi) * 100.0).round() / 100.0;
        let was = (self.st.desk.zoom(), self.st.desk.list, self.st.desk.size, self.st.desk.board);
        if self.run.role == Role::Clock {
            let r = crate::views::clock::size(&self.st, &self.gfx.shared);
            let by = match (left, down) {
                (true, true) => (w / r.0).max(h / r.1),
                (true, _) => w / r.0,
                _ => h / r.1,
            };
            self.st.desk.size = Some(near(by / k * crate::views::clock::zoom(&self.st), (Floating::SIZE_MIN, Floating::SIZE_MAX)));
        } else if self.run.role == Role::Battery {
            use crate::views::charge;
            let r = charge::size(&self.st, &self.gfx.shared);
            let by = match (left, down) {
                (true, true) => (w / r.0).max(h / r.1),
                (true, _) => w / r.0,
                _ => h / r.1,
            };
            self.st.desk.zoom = Some(near(by / one, charge::ZOOM));
        } else if self.run.role.borrows() {
            use crate::views::{board, stickies};
            let (now, wide, high) = match self.run.role {
                Role::Board => (board::shape(&self.st), board::WIDE, board::TALL),
                _ => (stickies::shape(&self.st, &self.gfx.shared), stickies::WIDE, stickies::tall(&self.st)),
            };
            let pull = |on: bool, v: f32, was: f32, (lo, hi): (f32, f32)| if on { (v / k).clamp(lo, hi).round() } else { was };
            self.st.desk.board = Some((pull(left, w, now.0, wide), pull(down, h, now.1, high)));
        } else {
            use crate::views::gadget;
            if left {
                self.st.desk.zoom = Some(near(w / gadget::W / one, gadget::ZOOM));
            }
            if down {
                let k = one * self.st.desk.zoom();
                self.st.desk.list = Some((h / k - gadget::around(&self.st)).clamp(gadget::LIST.0, gadget::LIST.1).round());
            }
        }
        if was != (self.st.desk.zoom(), self.st.desk.list, self.st.desk.size, self.st.desk.board) {
            self.resized(was.0);
        }
    }
    /// It has another size, and its upper right corner stays where it is.
    fn resized(&mut self, was: f32) {
        if self.st.desk.zoom() != was {
            if let Some(s) = self.screens.first_mut() {
                let m = s.m.clone();
                if s.fit(&self.st, &m).is_err() {
                    self.dirty = topic::ALL;
                }
            }
            self.sharp_icons();
            self.restyle();
        }
        if let Some(at) = self.left.at {
            self.corner(at);
        }
    }
    /// That is its size from now on.
    pub fn put_stretch(&mut self) {
        self.st.desk.held = false;
        let d = &mut self.st.desk;
        if self.run.role == Role::Clock {
            if let Some(size) = d.size.take() {
                self.set(|c| c.clock.size = size);
            }
        } else {
            (self.left.zoom, self.left.list, self.left.board) = (d.zoom, d.list, d.board);
        }
        self.dirty |= topic::VIEW;
        self.keep_place();
    }
    pub fn unstretch(&mut self) {
        let was = self.st.desk.zoom();
        (self.st.desk.zoom, self.st.desk.list, self.st.desk.board) = (None, None, None);
        self.st.desk.size = (self.run.role == Role::Clock).then_some(1.0);
        self.resized(was);
        self.put_stretch();
    }
    /// The settings of the clock are others now.
    pub fn clock_changed(&mut self) {
        self.dirty |= topic::VIEW;
        self.after(Tick::Restyle, 0);
        self.later(Tick::Second, 0);
        self.set_level();
    }
    pub fn fold(&mut self, on: bool) {
        self.set_field(None);
        if on && self.run.role.borrows() {
            self.give_back();
        }
        if on {
            self.hide_locked();
        }
        self.left.fold(on);
        self.st.desk.folded = on;
        self.dirty |= topic::VIEW;
        if let Some(at) = self.left.at {
            self.go_to(at);
        }
        self.keep_place();
    }
    /// Where it is written down how it was left.
    fn place(&self) -> String {
        match self.run.role {
            Role::Clock => kept::CLOCK.into(),
            Role::Board => kept::BOARD.into(),
            Role::Notes => kept::NOTES.into(),
            Role::Battery => kept::BATTERY.into(),
            Role::Slip(id) => kept::slip(id),
            _ => kept::WIDGET.into(),
        }
    }
    fn keep_place(&self) {
        let _ = vault::own().save(&self.place(), &self.left);
    }
    /// It is not wanted above a film or a game.
    fn make_room(&mut self) {
        let Some(s) = self.screens.first() else { return };
        let front = wins::foreground();
        let on = wins::fullscreen(front);
        let was = self.over.filter(|h| wins::fullscreen(*h) == Some(s.m.id));
        let now = over(front, on == Some(s.m.id) || util::monitor_of(front) == s.m.id, on == Some(s.m.id), was);
        let stays = self.stays();
        let hidden = !stays && self.over.is_some_and(|w| w != self.above.0);
        let hide = !stays && now.is_some() && !wanted_above(now, &mut self.above);
        if hide != hidden {
            for h in [s.show, s.input] {
                win::visible(h, !hide);
            }
            if !hide {
                self.set_level();
            }
        } else if stays && now.is_some() && self.shown.menu.is_none() {
            // A film may lie above all others itself.
            self.set_level();
        } else if self.run.role == Role::Clock && !self.st.cfg.clock.above && self.shown.menu.is_none() {
            // Windows come and go, and so does the desktop in front of them.
            self.set_level();
        }
        self.over = now;
    }
    /// The clock and the clipboard come with the bar and go with it. Nobody else would take them away.
    fn alone_now(&mut self) -> bool {
        // An update takes a moment.
        const PATIENCE: Duration = Duration::from_secs(20);
        match (self.st.desk.running, self.st.desk.gone) {
            (true, _) => self.st.desk.gone = Some(None),
            (false, Some(None)) => self.st.desk.gone = Some(Some(Instant::now())),
            _ => {}
        }
        matches!(self.st.desk.gone, Some(Some(t)) if t.elapsed() > PATIENCE)
    }
    fn furnish_clock(&mut self) -> Result<()> {
        self.left = vault::own().load(kept::CLOCK).unwrap_or_default();
        self.st.now = util::local_now();
        // Whoever starts it by hand wants to see it.
        self.set(|c| c.clock.show = true);
        self.look();
        self.place_widget();
        self.look_at_shell();
        self.wallpaper();
        self.at(Tick::Second, Instant::now());
        self.open(What::Clock, None, None);
        Ok(())
    }
    /// The time goes on, once a second if the seconds can be seen and once a minute if not.
    pub fn clock_ticks(&mut self) {
        let into = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.subsec_millis() as u64);
        let now = util::local_now();
        if now != self.st.now {
            self.st.now = now;
            self.dirty |= topic::CLOCK;
        }
        let more = if self.st.cfg.clock.seconds { 0 } else { 59 - now.rem_euclid(60) as u64 };
        self.later(Tick::Second, more * 1000 + 1000 - into + 8);
    }
    /// How it was left the last time. `shown`: it was put away then, and somebody wants to see all of it.
    fn as_it_was(&mut self, shown: bool) {
        self.above.1 = shown.then(Instant::now);
        self.left = vault::own().load(&self.place()).unwrap_or_default();
        if shown && self.left.folded {
            self.left.fold(false);
            self.keep_place();
        }
        self.st.desk.folded = self.left.folded;
        (self.st.desk.zoom, self.st.desk.list, self.st.desk.board) = (self.left.zoom, self.left.list, self.left.board);
    }
    fn furnish_board(&mut self, shown: bool) -> Result<()> {
        self.as_it_was(shown);
        self.st.desk.choosing = Some(false);
        // Whoever starts it by hand wants to see it.
        self.set(|c| c.board.show = true);
        self.read_clips();
        // Files the copy before this one has lent, if it did not end as it should, perhaps with new drawings.
        let left = self.lending.leftovers(vault::own(), self.st.stash.items.iter().filter_map(|i| i.face()).filter(|p| own_picture(p)));
        self.redrawn(left);
        // It tells what is not on the disk.
        win::call(Role::Shell, Call::Clips);
        self.look();
        self.place_widget();
        self.look_at_shell();
        self.wallpaper();
        self.st.now = util::local_now();
        self.at(Tick::Minute, Instant::now());
        self.open(What::Board, None, None);
        Ok(())
    }
    /// A single note, where it was the last time.
    fn furnish_slip(&mut self) -> Result<()> {
        self.as_it_was(false);
        self.look();
        self.place_widget();
        self.look_at_shell();
        self.wallpaper();
        self.st.now = util::local_now();
        self.at(Tick::Minute, Instant::now());
        self.fill_stickies();
        self.open(What::Stickies, None, None);
        self.slip_over();
        Ok(())
    }
    fn furnish_stickies(&mut self, wish: usize) -> Result<()> {
        self.as_it_was(wish != 0);
        // Whoever starts it by hand wants to see it.
        self.set(|c| c.stickies.show = true);
        self.look();
        self.place_widget();
        self.look_at_shell();
        self.wallpaper();
        self.st.now = util::local_now();
        self.at(Tick::Minute, Instant::now());
        self.fill_stickies();
        self.open(What::Stickies, None, None);
        if !self.unread.is_empty() {
            self.say(tr("Some of your data cannot be read right now"), tr("Smooth tries again and leaves it alone until then"));
            self.after(Tick::Reread, 5000);
        }
        self.tidy_notes();
        self.wished(wish);
        Ok(())
    }
    fn furnish_widget(&mut self, shown: bool) -> Result<()> {
        self.as_it_was(shown);
        self.look();
        self.place_widget();
        self.look_at_shell();
        self.look_after();
        self.refresh_apps();
        self.wallpaper();
        self.st.now = util::local_now();
        self.at(Tick::Minute, Instant::now());
        self.open(What::Gadget, None, None);
        Ok(())
    }
    /// The first moments: what there is to know, and then the window.
    pub fn furnish(&mut self, pane: usize) -> Result<()> {
        if self.run.role == Role::Widget {
            return self.furnish_widget(pane != 0);
        }
        if self.run.role == Role::Clock {
            return self.furnish_clock();
        }
        if self.run.role == Role::Board {
            return self.furnish_board(pane != 0);
        }
        if self.run.role == Role::Notes {
            return self.furnish_stickies(pane);
        }
        if self.run.role == Role::Battery {
            return self.furnish_battery();
        }
        if let Role::Slip(_) = self.run.role {
            return self.furnish_slip();
        }
        self.left = vault::own().load(kept::MANAGER).unwrap_or_default();
        self.st.desk.no_picture = self.left.no_picture;
        self.look();
        self.build_window()?;
        self.windows();
        self.look_at_shell();
        self.look_after();
        self.st.model = Some(Box::new(render::model(&self.st)));
        self.refresh_apps();
        self.wallpaper();
        self.st.now = util::local_now();
        let now = Instant::now();
        for t in [Tick::Minute, Tick::Limits] {
            self.at(t, now);
        }
        if self.st.cfg.general.updates {
            self.after(Tick::Update, 1500);
        }
        if !self.unread.is_empty() {
            self.say(tr("Some of your data cannot be read right now"), tr("Smooth tries again and leaves it alone until then"));
            self.after(Tick::Reread, 5000);
        }
        self.open(What::Manager(Pane::of(pane)), None, None);
        // Complete before it is seen.
        self.settle();
        if let Some(h) = self.handle() {
            win::present(h, Some(self.left.max), !self.run.hands_off);
        }
        self.fit_window();
        Ok(())
    }

    /// Whether Smooth runs, once a second: nobody tells when it has crashed.
    pub fn look_at_shell(&mut self) {
        if !self.desk() {
            // The bar itself only wants to know what else is there, for its settings.
            let widget = win::there(Role::Widget);
            if std::mem::replace(&mut self.st.desk.widget, widget) != widget {
                self.dirty |= topic::VIEW;
            }
            if matches!(self.panel(), Some(What::Settings(_))) {
                self.later(Tick::Desk, 1000);
            }
            return;
        }
        let now = win::shell();
        let d = &mut self.st.desk;
        if now != self.shell {
            self.shell = now;
            (d.running, d.trial) = (now.is_some(), now.is_some_and(|s| s.1));
            d.since = now.and_then(|s| util::process_began(s.0)).map(util::to_local);
            self.dirty |= topic::VIEW;
            self.look_after();
        }
        let d = &mut self.st.desk;
        let widget = win::there(Role::Widget);
        if d.widget != widget {
            d.widget = widget;
            self.dirty |= topic::VIEW;
        }
        if d.notice.as_ref().is_some_and(|n| n.2 <= Instant::now()) {
            d.notice = None;
            self.dirty |= topic::VIEW;
        }
        if self.run.role.floats() {
            self.make_room();
            if self.run.role == Role::Board {
                self.look_for_pointer();
                self.read_clips();
            }
            if self.run.role == Role::Battery {
                self.look_at_battery();
            }
            if self.run.role.follows() && self.alone_now() {
                self.quit();
            }
        } else {
            // The bar goes on while somebody looks at this window.
            let written = vault::own().stamps(&COUNTED);
            if written != self.counted {
                self.counted = written;
                self.look_after();
            }
        }
        // Below the windows it follows the desktop, which should not take long.
        self.later(Tick::Desk, if self.run.role == Role::Clock && !self.st.cfg.clock.above { 400 } else { 1000 });
    }
    /// Count what is kept, and see which version there was before.
    pub fn look_after(&self) {
        let link = self.link.clone();
        util::thread("things", move || {
            link.send(Msg::Things(deeds::things(vault::own())));
            link.send(Msg::Before(crate::update::earlier()));
        });
    }
    /// A word in the window itself; there may be no pill.
    pub fn note(&mut self, title: &str, body: &str) {
        self.st.desk.notice = Some((title.into(), body.into(), Instant::now() + NOTICE));
        self.dirty |= topic::VIEW;
    }

    pub fn desk_event(&mut self, e: Ev) {
        match e {
            Ev::Sized(_) => self.fit_window(),
            Ev::Close(_) => self.quit(),
            _ => {}
        }
    }
    pub fn desk_called(&mut self, c: Call, more: usize) {
        match c {
            Call::Show if self.run.role.folds() || self.run.role.notes() => {
                self.fold(false);
                self.above.1 = Some(Instant::now());
                self.make_room();
                if let Some(s) = self.screens.first() {
                    s.raise();
                }
                if self.run.role == Role::Notes {
                    self.wished(more);
                }
            }
            // There is nothing more of it to show.
            Call::Show if matches!(self.run.role, Role::Clock | Role::Battery) => {}
            Call::Gather if self.run.role.floats() => self.gather(),
            Call::Gather => {}
            Call::Show => {
                if let Some(h) = self.handle() {
                    win::present(h, None, !self.run.hands_off);
                }
                self.open(What::Manager(Pane::of(more)), None, None);
            }
            Call::Quit => self.quit(),
            // After an update, for those who are still the version before.
            Call::Restart if more == number(Version::own()) => {}
            Call::Restart => self.start_again(),
            Call::Reload => {
                self.reload();
                if self.run.role.notes() {
                    // All of them may have been cleared.
                    self.sync_notes();
                }
                if !self.run.role.follows() {
                    self.look_after();
                }
            }
            Call::Clips if self.run.role == Role::Board => {
                self.st.desk.code = (more != 0).then_some(more as i64);
                self.dirty |= topic::VIEW;
                self.read_clips();
            }
            Call::WordsRead if self.run.role == Role::Board => self.words_there(more),
            Call::NoteShow if self.run.role == Role::Notes => {
                self.fold(false);
                self.wished(more);
            }
            Call::Notes if self.run.role.notes() => drop(self.sync_notes()),
            _ => {}
        }
    }

    /// Something done to Smooth as a whole.
    pub fn deed(&mut self, d: Deed) {
        if self.st.desk.busy.is_some() {
            return;
        }
        self.set_field(None);
        let link = self.link.clone();
        let toml = || (tr("Settings of Smooth"), "*.toml");
        match d {
            Deed::Reset => {
                self.set(reset);
                self.say(tr("The settings are back to how Smooth came"), "");
            }
            Deed::NoRecall => self.debloat(Do::Switch(Id::Recall, true)),
            Deed::Remove(e) => {
                self.say(&tr("Uninstalling {}").replace("{}", crate::views::debloat::app(e).0), "");
                self.debloat(Do::Remove(e));
            }
            Deed::CopyReport => {
                if let Some((_, t)) = self.st.desk.things.crash.clone() {
                    if self.copy(&t) {
                        self.say(tr("Copied"), tr("Paste it where you want to tell about it"));
                    }
                }
            }
            Deed::Widget(on) => {
                let done = install::set_widget_starts(on).map_err(|e| e.message()).and_then(|_| {
                    if on {
                        // All of it, even if it was folded when it was put away.
                        deeds::spawn(&["--widget", "1"])
                    } else {
                        win::call(Role::Widget, Call::Quit);
                        Ok(())
                    }
                });
                if let Err(e) = done {
                    self.say(tr("That did not work"), &e);
                }
                self.after(Tick::Desk, 300);
            }
            Deed::Gather => {
                for r in Role::ALL.into_iter().filter(|r| r.floats()) {
                    win::tell(r, Call::Gather, 0);
                }
            }
            Deed::Backup => util::thread("save as", move || link.send(Msg::Chosen(d, pick::save(toml(), "smooth.toml")))),
            Deed::Restore => util::thread("open", move || link.send(Msg::Chosen(d, pick::open(toml())))),
            Deed::NotesOut => util::thread("save as", move || link.send(Msg::Chosen(d, pick::save((tr("Sticky notes"), "*.json"), "notes.json")))),
            Deed::NotesIn => util::thread("open", move || link.send(Msg::Chosen(d, pick::open((tr("Sticky notes"), "*.json"))))),
            Deed::NoteSound(_) => util::thread("open", move || link.send(Msg::Chosen(d, pick::open((tr("Sound"), "*.wav"))))),
            Deed::NotePicture(_) => util::thread("open", move || link.send(Msg::Chosen(d, pick::file()))),
            Deed::AddGame => {
                if !self.desk() {
                    // The bar's own panels lie above every other window.
                    self.close(false);
                }
                util::thread("open", move || link.send(Msg::Chosen(d, pick::open((tr("Program"), "*.exe")))));
            }
            Deed::Start | Deed::Trial | Deed::Stop | Deed::Restart | Deed::TaskbarBack | Deed::Clear(_) | Deed::GoBack => {
                // Nothing of what was changed a moment ago is lost, and nothing comes back later.
                self.save();
                self.st.desk.busy = Some(d);
                self.dirty |= topic::VIEW;
                util::thread("deed", move || {
                    let r = match d {
                        Deed::Start => deeds::start(false),
                        Deed::Trial => deeds::trial(),
                        Deed::Stop => deeds::stop(),
                        Deed::Restart => deeds::restart(),
                        Deed::TaskbarBack => deeds::taskbar_back(),
                        Deed::Clear(k) => deeds::clear(k),
                        _ => deeds::go_back(),
                    };
                    link.send(Msg::Done(d, r));
                });
            }
        }
    }
    /// A file was chosen for it, or the user has changed their mind.
    pub fn chosen(&mut self, d: Deed, path: Option<String>) {
        let Some(path) = path else { return };
        let name = Path::new(&path).file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        match d {
            Deed::Backup => match deeds::backup(Path::new(&path), &self.st.cfg) {
                Ok(()) if deeds::private(&self.st.cfg) => {
                    self.say(tr("Your settings are saved"), tr("It holds private addresses, such as those of your calendars. Share it with care"));
                }
                Ok(()) => self.say(tr("Your settings are saved"), &name),
                Err(e) => self.say(tr("That did not work"), &e),
            },
            Deed::Restore => match deeds::restore(Path::new(&path), &self.st.cfg) {
                Ok((new, lost)) => {
                    self.set(|c| {
                        let kept = (c.general.welcomed, c.ai.claude);
                        *c = new;
                        (c.general.welcomed, c.ai.claude) = kept;
                    });
                    if lost.is_empty() {
                        self.say(tr("Your settings are back"), &name);
                    } else {
                        const FEW: usize = 6;
                        let more = if lost.len() > FEW { ", …" } else { "" };
                        self.say(tr("Restored, except for what could not be read"), &(lost[..lost.len().min(FEW)].join(", ") + more));
                    }
                }
                Err(e) => self.say(tr("That did not work"), &e),
            },
            Deed::NotesOut => self.notes_out(&path),
            Deed::NotesIn => self.notes_in(&path),
            Deed::NoteSound(id) => self.note_sound(id, &path),
            Deed::NotePicture(id) => self.pictures_on(id, vec![path]),
            Deed::AddGame => {
                let mut new = false;
                self.set(|c| new = c.games.add(&path));
                self.say(if new { tr("Added") } else { tr("That one is there already") }, &name);
            }
            _ => {}
        }
    }
    pub fn done(&mut self, d: Deed, r: std::result::Result<(), String>) {
        self.st.desk.busy = None;
        self.dirty |= topic::VIEW;
        self.look_at_shell();
        self.look_after();
        match (d, r) {
            (_, Err(e)) => self.say(tr("That did not work"), &e),
            (Deed::GoBack, _) => self.others_too(),
            (Deed::TaskbarBack, _) => self.say(tr("The Windows taskbar is back"), ""),
            (Deed::Clear(_), _) => {
                // Where there was no bar to do it, nobody has told those who still show the settings from before.
                self.reload();
                win::call_others(Call::Reload);
                self.say(tr("Cleared"), "");
            }
            _ => {}
        }
    }
    /// The new version is in place. The bar makes room for it, and so does this window.
    pub fn renewed(&mut self) {
        win::tell(Role::Shell, Call::Quit, 1);
        self.others_too();
    }
    /// Another version is in place: the window and the widget are both to be of that one.
    fn others_too(&mut self) {
        for r in Role::ALL.into_iter().chain(win::slips()).filter(|r| r.desk()).filter(|r| *r != self.run.role) {
            win::tell(r, Call::Restart, 0);
        }
        self.start_again();
    }
    /// Write down how the window is left.
    pub fn leave_window(&mut self) {
        if self.run.role.floats() {
            return self.keep_place();
        }
        let Some((h, scale)) = self.screens.first().map(|s| (s.input, s.scale)) else { return };
        let mut now = self.left.clone();
        now.no_picture = self.st.desk.no_picture;
        if let Some((at, size, max)) = win::resting(h) {
            (now.at, now.size, now.max) = (Some(at), Some(((size.0 as f32 / scale).round() as i32, (size.1 as f32 / scale).round() as i32)), max);
        }
        if now != self.left {
            let _ = vault::own().save(kept::MANAGER, &now);
        }
    }
}

/// The edges something hanging from its upper right corner is pulled by at a point: the left one, and the lower one.
fn edges(r: Rect, zoom: f32, x: f32, y: f32) -> Option<(bool, bool)> {
    // They are as wide on the screen whatever its own size is, and leave enough of a small one to drag it by.
    let (near, corner) = ((7.0 / zoom).min(r.h / 5.0), (18.0 / zoom).min(r.h / 3.0));
    if !r.contains(x, y) {
        return None;
    }
    let (left, down) = (x - r.x, r.bottom() - y);
    match (left < near, down < near) {
        _ if left < corner && down < corner => Some((true, true)),
        (false, false) => None,
        both => Some(both),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::rect;

    #[test]
    fn what_belongs_to_the_bar_does_nothing_here() {
        let _english = crate::render::english();
        let here = |a| here(a, Role::Manager);
        assert_eq!(here(Act::Open(What::Settings(Page::Ai))), Some(Act::Open(What::Manager(Pane::Set(Page::Ai)))));
        assert_eq!(here(Act::Open(What::Settings(Page::About))), Some(Act::Open(What::Manager(Pane::Updates))));
        assert_eq!(here(Act::Open(What::Update)), Some(Act::Open(What::Manager(Pane::Updates))));
        for w in [What::Home, What::Start, What::Quick(Quick::Main), What::Clips] {
            assert_eq!((here(Act::Open(w.clone())), here(Act::Toggle(w))), (None, None));
        }
        assert_eq!((here(Act::Close), here(Act::Quit)), (None, None));
        let menu = Act::Open(What::Menu(Menu::Sure(Deed::Reset)));
        assert_eq!(here(menu.clone()), Some(menu));
        assert_eq!(here(Act::Deed(Deed::Stop)), Some(Act::Deed(Deed::Stop)));
    }
    #[test]
    fn it_is_pulled_by_its_left_and_lower_edge() {
        let r = rect(100.0, 50.0, 340.0, 500.0);
        assert_eq!(edges(r, 1.0, 102.0, 200.0), Some((true, false)));
        assert_eq!(edges(r, 1.0, 300.0, 547.0), Some((false, true)));
        assert_eq!(edges(r, 1.0, 112.0, 540.0), Some((true, true)), "the corner is larger than the edges");
        // The upper right corner stays where it is, and so do the edges next to it.
        for (x, y) in [(438.0, 200.0), (300.0, 52.0), (438.0, 52.0), (270.0, 300.0), (99.0, 200.0), (300.0, 551.0)] {
            assert_eq!(edges(r, 1.0, x, y), None, "{x} {y}");
        }
        // Most of a small clock is there to drag it.
        assert_eq!(edges(rect(0.0, 0.0, 80.0, 30.0), 0.5, 40.0, 20.0), None);
        assert_eq!(edges(rect(0.0, 0.0, 80.0, 30.0), 0.5, 40.0, 26.0), Some((false, true)));
    }
    #[test]
    fn the_settings_of_the_clock_are_a_page_of_the_manager() {
        let _english = crate::render::english();
        assert_eq!(here(Act::Open(What::Settings(Page::Clock)), Role::Clock), Some(Act::Open(What::Manager(Pane::Set(Page::Clock)))));
        assert_eq!(here(Act::Unstretch, Role::Clock), Some(Act::Unstretch));
        assert_eq!(here(Act::Open(What::Settings(Page::Floating)), Role::Battery), Some(Act::Open(What::Manager(Pane::Set(Page::Floating)))));
        assert_eq!(here(Act::Unstretch, Role::Battery), Some(Act::Unstretch));
        assert_eq!((here(Act::Unstretch, Role::Manager), here(Act::Fold(true), Role::Clock)), (None, None));
        assert_eq!(here(Act::Fold(true), Role::Board), Some(Act::Fold(true)));
        assert_eq!(here(Act::Paste(3), Role::Board), Some(Act::Paste(3)));
    }
    #[test]
    fn the_widget_makes_room_for_what_is_full_screen() {
        let _english = crate::render::english();
        assert_eq!(over(5, true, true, None), Some(5));
        assert_eq!(over(5, true, false, None), None);
        // Work on another screen does not bring it back above the film.
        assert_eq!(over(7, false, false, Some(5)), Some(5));
        assert_eq!(over(7, false, true, None), None, "full screen, but not here");
        // Another window in front of the film does.
        assert_eq!(over(7, true, false, Some(5)), None);
    }
    #[test]
    fn what_is_asked_for_above_a_film_stays_above_that_one() {
        let mut above = (0, None);
        assert!(!wanted_above(Some(5), &mut above), "nobody has asked");
        above.1 = Some(Instant::now());
        // The panel it was asked in is still in front, and then the film again.
        assert!(!wanted_above(None, &mut above));
        assert!(wanted_above(Some(5), &mut above) && wanted_above(Some(5), &mut above));
        assert!(!wanted_above(Some(6), &mut above), "another one");
        above.1 = Instant::now().checked_sub(Duration::from_secs(60));
        assert!(!wanted_above(Some(7), &mut above), "that was long ago");
    }
    #[test]
    fn a_reset_does_not_welcome_again() {
        let _english = crate::render::english();
        let mut c = Config::default();
        (c.general.welcomed, c.ai.claude, c.look.tint) = (true, true, 0.42);
        c.games.exes.push("a.exe".into());
        reset(&mut c);
        let mut fresh = Config::default();
        (fresh.general.welcomed, fresh.ai.claude) = (true, true);
        assert_eq!(c, fresh);
    }
    #[test]
    fn versions_have_a_number_each() {
        let _english = crate::render::english();
        let all = [Version(0, 6, 1), Version(0, 7, 0), Version(0, 7, 1), Version(1, 0, 0)].map(number);
        assert!(all.windows(2).all(|w| w[0] < w[1]));
        assert_ne!(number(Version(0, 0, 1)), 0);
    }
}
