//! The window to manage Smooth from. It is a copy of this program that stands next to the bar, or in for it: it shows the state
//! and changes the settings with the same means, but leaves the taskbar, the keys and the lists alone.
use crate::app::{App, Tick};
use crate::input::Grab;
use crate::jobs::Msg;
use crate::kept;
use crate::overlay::Overlay;
use crate::state::*;
use crate::views::{manager, topic};
use crate::win::{self, Call, Ev, Role};
use crate::{deeds, install, pick, render};
use smooth_core::config::Config;
use smooth_core::i18n::tr;
use smooth_core::layout::reachable;
use smooth_core::release::Version;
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
        Act::Open(What::Quick(Quick::Tray) | What::Customize) => a,
        Act::Fold(_) if role != Role::Widget => return None,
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

impl App {
    /// Something that another copy shows, or should be started for.
    pub fn elsewhere(&mut self, a: &Act) -> bool {
        match a {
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
    fn handle(&self) -> Option<isize> {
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
    /// Put the small widget on the screen its corner is on, or on the nearest one there is.
    fn build_widget(&mut self, at: (i32, i32)) -> Result<()> {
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
        self.corner(at);
        Ok(())
    }
    fn corner(&mut self, at: (i32, i32)) {
        self.left.at = Some(at);
        if let Some(s) = self.screens.first() {
            self.st.desk.corner = s.desktop_point(at.0, at.1);
        }
        self.dirty |= topic::VIEW;
    }
    /// Where it was the last time, or beside the upper right corner of the main screen.
    pub fn place_widget(&mut self) {
        let first = || util::monitors().first().map_or((400, 100), |m| (m.x + m.w - (28.0 * m.scale) as i32, m.y + (96.0 * m.scale) as i32));
        let at = self.left.at.unwrap_or_else(first);
        if self.build_widget(at).is_err() {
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
            if self.build_widget((pointer.0 + 20, pointer.1 - 20)).is_err() {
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
        self.keep_place();
    }
    pub fn fold(&mut self, on: bool) {
        self.set_field(None);
        (self.left.folded, self.st.desk.folded) = (on, on);
        self.dirty |= topic::VIEW;
        self.keep_place();
    }
    fn keep_place(&self) {
        let _ = vault::own().save(kept::WIDGET, &self.left);
    }
    /// It is not wanted above a film or a game.
    fn make_room(&mut self) {
        let Some(s) = self.screens.first() else { return };
        let front = wins::foreground();
        let on = wins::fullscreen(front);
        let was = self.over.filter(|h| wins::fullscreen(*h) == Some(s.m.id));
        let now = over(front, on == Some(s.m.id) || util::monitor_of(front) == s.m.id, on == Some(s.m.id), was);
        if now.is_some() != self.over.is_some() {
            for h in [s.show, s.input] {
                win::visible(h, now.is_none());
            }
            if now.is_none() {
                s.raise();
            }
        }
        self.over = now;
    }
    fn furnish_widget(&mut self) -> Result<()> {
        self.left = vault::own().load(kept::WIDGET).unwrap_or_default();
        self.st.desk.folded = self.left.folded;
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
            return self.furnish_widget();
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
        if self.run.role == Role::Widget {
            self.make_room();
        } else {
            // The bar goes on while somebody looks at this window.
            let written = vault::own().stamps(&COUNTED);
            if written != self.counted {
                self.counted = written;
                self.look_after();
            }
        }
        self.later(Tick::Desk, 1000);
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
            Call::Show if self.run.role == Role::Widget => {
                self.fold(false);
                if let Some(s) = self.screens.first().filter(|_| self.over.is_none()) {
                    s.raise();
                }
            }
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
                self.look_after();
            }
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
                        deeds::spawn(&["--widget"])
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
            Deed::Backup => util::thread("save as", move || link.send(Msg::Chosen(d, pick::save(toml(), "smooth.toml")))),
            Deed::Restore => util::thread("open", move || link.send(Msg::Chosen(d, pick::open(toml())))),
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
        for r in [Role::Manager, Role::Widget].into_iter().filter(|r| *r != self.run.role) {
            win::tell(r, Call::Restart, 0);
        }
        self.start_again();
    }
    /// Write down how the window is left.
    pub fn leave_window(&mut self) {
        if self.run.role == Role::Widget {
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

#[cfg(test)]
mod tests {
    use super::*;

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
