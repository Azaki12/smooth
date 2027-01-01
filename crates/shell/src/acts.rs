//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::overlay::{grows_from, panel_owner, Slot};
use crate::state::*;
use crate::surface::{Poke, STEP};
use crate::views::topic;
use crate::{jobs, kept};
use smooth_core::config::{Ahead, Island};
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_core::stash::StashKind;
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::{quickadd, Rect};
use smooth_platform::{self as os, apps, audio, calls, clipboard, media, net, notify, power, taskbar, tray, util, vault, wallpaper, wins};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

impl App {
    pub fn show_desktop(&mut self) {
        self.close(false);
        if !taskbar::toggle_desktop() {
            self.say(tr("Show desktop"), tr("That did not work"));
        }
    }
    /// End them. Many end by themselves with the first one, so whether one is left shows a moment later.
    fn end_all(&mut self, pids: Vec<u32>, name: String) {
        let left = pids.into_iter().filter(|p| !wins::end_task(*p)).map(|p| (p, name.clone()));
        self.ending.extend(left);
        if !self.ending.is_empty() {
            self.later(Tick::Ended, 700);
        }
    }
    pub fn act(&mut self, a: Act, at: At) {
        // A menu is gone once something was chosen from it.
        if at.slot == Slot::Menu {
            self.close_menu();
        }
        let a = if self.desk() { crate::desk::here(a, self.run.role).unwrap_or(Act::None) } else { a };
        if self.elsewhere(&a) {
            return;
        }
        match a {
            Act::None | Act::Slide(_) => {}
            Act::Open(What::Menu(m)) => {
                // A menu of the bar has nothing to do with the panel that is open next to it.
                if matches!(at.slot, Slot::Bar(i) if self.panel().is_some_and(|p| grows_from(&self.st, p) != Some(i))) {
                    self.close(false);
                }
                self.open_menu(What::Menu(m), at.monitor, at.x, at.y)
            }
            // It must not take the keyboard from whatever the screenshot is for.
            Act::Open(What::Shot) => self.open_soft(What::Shot, at.monitor, at.from),
            Act::Open(w) => {
                let from = matches!(w, What::Windows(_)).then_some(at.from);
                self.open(w, Some(at.monitor), from)
            }
            Act::Toggle(w) => {
                if self.is_open(&w, at.monitor) && !self.soft {
                    match w {
                        What::Folder(_) | What::Widget(Island::Apps) if self.st.arranging => self.shake(at.monitor),
                        _ => self.close(true),
                    }
                } else {
                    let from = (self.st.cfg.bar.floats() && panel_owner(&w).is_some() || matches!(w, What::Folder(_) | What::Widget(Island::Apps))).then_some(at.from);
                    self.open(w, Some(at.monitor), from)
                }
            }
            Act::Close => self.close(true),

            Act::App(id) => self.app(&id, at.monitor),
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            Act::Launch(id) => self.launch(id, false),
            Act::Admin(id) => self.launch(id, true),
            Act::NewWindow(id) => self.launch(id, false),
            Act::Private(id, exe) => {
                self.expect();
                self.close(false);
                self.starts(&id);
                util::thread("launch", move || {
                    if let Some(option) = smooth_core::search::private_window(&exe) {
                        apps::launch_with(&id, &exe, option);
                    }
                });
            }
            Act::Pin(id) => {
                let mut v = self.st.pins().to_vec();
                if !v.contains(&id) {
                    v.push(id);
                }
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::Unpin(id) => {
                let mut v = self.st.pins().to_vec();
                v.retain(|p| *p != id);
                self.set(|c| {
                    c.bar.pins = Some(v);
                    c.bar.take_out(&id);
                    c.bar.tidy_folders();
                });
            }
            Act::StartPin(id, on) => {
                let mut v = crate::views::start::pinned(&self.st);
                v.retain(|p| *p != id);
                if on {
                    v.push(id);
                }
                self.set(|c| c.bar.start_pins = Some(v));
            }
            Act::Uninstall(id) => {
                self.expect();
                self.close(false);
                if let Some(a) = self.st.app(&id).cloned() {
                    if matches!(a.remove, Remove::Package(_)) {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
                    }
                    jobs::uninstall(&self.link, a);
                }
            }
            Act::HideApp(id) => self.set(|c| {
                c.bar.take_out(&id);
                c.bar.tidy_folders();
                c.bar.hidden_apps.push(id);
            }),
            Act::ChooseIcon(id) => {
                self.close(false);
                jobs::choose_icon(&self.link, id);
            }
            Act::ResetIcon(id) => self.set(|c| {
                c.bar.icons.remove(&id);
            }),
            Act::CloseApp(id) => {
                for h in self.windows_of(&id, at.monitor) {
                    wins::close(h);
                }
            }
            Act::EndTask(id) => {
                let mut pids: Vec<u32> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(&id)).map(|w| w.pid).collect();
                pids.sort_unstable();
                pids.dedup();
                self.end_all(pids, self.st.app_name(&id));
            }
            Act::EndProcess(pid) => {
                if !wins::end_task(pid) {
                    self.say(tr("Windows did not allow it"), "");
                }
            }
            Act::Program(exe) => match self.st.app_of(&exe).cloned() {
                Some(id) => self.show(&id),
                // It has no window. What can be done with it is in its menu.
                None => self.open_menu(What::Menu(Menu::Program(exe)), at.monitor, at.x, at.y),
            },
            Act::EndProgram(exe) => {
                // Automatic checks end nothing.
                let all = if self.run.hands_off || crate::views::menu::of_windows(&exe) { vec![] } else { os::stats::running(&exe) };
                self.end_all(all, self.st.app_name(&exe));
                self.later(Tick::Stats, 300);
                self.after(Tick::Windows, 300);
            }
            Act::Window(h) => {
                self.close(false);
                wins::activate(h);
            }
            Act::ShowDesktop => self.show_desktop(),
            Act::SaveLayout(id) => self.save_layout(id),
            Act::BringLayout(id) => self.bring_layout(id),
            Act::Pair(key) => self.bring_pair(&key, at.monitor),
            // One that is still to come, and has to be filled in.
            Act::Button(0) => {
                self.set(|c| c.bar.add_button());
                self.act(Act::Open(What::Settings(Page::Apps)), at);
                if let Some(b) = self.st.cfg.bar.buttons.last().filter(|b| b.target.is_empty()) {
                    self.set_field(Some(Field::ButtonDoes(b.id)));
                    self.reveal = true;
                }
            }
            Act::Button(id) => {
                let Some(b) = self.st.cfg.bar.buttons.iter().find(|b| b.id == id).cloned() else { return };
                if b.target.is_empty() {
                    return self.act(Act::Open(What::Settings(Page::Apps)), at);
                }
                if b.does == smooth_core::buttons::Does::App {
                    return self.act(Act::App(b.target), at);
                }
                self.expect();
                self.close(false);
                jobs::press(&self.link, self.st.button_name(&b), b.does, b.target);
            }
            Act::Desktop(d) => {
                self.close(true);
                // Automatic checks leave the user's desktops alone.
                if self.run.hands_off {
                    return;
                }
                // After two quick clicks Windows is still on its way for the first one.
                let mut now = self.st.desktops.clone();
                now.now = self.going.filter(|g| g.1.elapsed() < Duration::from_secs(1)).map_or(now.now, |g| g.0);
                self.going = if let os::desktops::Do::Go(n) = d { Some((n, Instant::now())) } else { None };
                if !os::desktops::ask(d, &now) {
                    self.going = None;
                    self.say(tr("That did not work"), tr("A program with more rights is in front"));
                }
            }
            Act::CloseWindow(h) => {
                wins::close(h);
                self.st.wins.retain(|x| x.hwnd != h);
                self.st.switch.retain(|x| *x != h);
                self.switch_all.retain(|x| *x != h);
                self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                self.dirty |= topic::ALL;
                self.after(Tick::Windows, 200);
            }

            Act::Media(c) => {
                if c == media::Cmd::Toggle {
                    // Do not wait for the player to answer.
                    if let Some(t) = &mut self.st.track {
                        (t.position, t.at, t.playing) = (t.now(), Instant::now(), !t.playing);
                        self.dirty |= topic::MEDIA;
                    }
                }
                let _ = self.to.media.send(c);
            }
            Act::Timer(s) => self.timer(s, false),
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::TimerPause => {
                if let Some(t) = &mut self.st.timer {
                    match t.paused.take() {
                        Some(left) => t.ends = Instant::now() + left,
                        None => t.paused = Some(t.left()),
                    }
                }
                self.timer_changed();
            }
            Act::TimerStop => {
                self.st.timer = None;
                self.timer_changed();
            }

            Act::Tab(t) => {
                self.set_field(None);
                self.st.tab = t;
                self.dirty |= topic::VIEW;
            }
            Act::Paste(id) => self.paste(id),
            Act::PasteAs(id, how) => self.paste_as(id, how),
            Act::StashCopy(id) => self.copy_item(id),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::Words(p) => self.open_words(p, at.monitor),
            Act::Reading => {}
            Act::TakeWords(all) => self.take_words(all),
            Act::Zoom(larger) => self.zoom_words(larger),
            Act::AllWords(p) => {
                jobs::words(&self.link, p, false);
                self.close(true);
            }
            Act::StashPin(id) => {
                // A snippet stays until it is deleted.
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id && !i.snippet()) {
                    i.pinned ^= true;
                }
                self.forget_pictures(vec![]);
            }
            Act::StashDelete(id) => {
                let gone = self.st.stash.remove(id);
                self.forget_pictures(gone);
            }
            Act::StashFloat => self.float_clips(),
            Act::City(x) => {
                self.st.drafts.insert(Field::City, TextBox::default());
                self.set_field(None);
                self.set(|c| c.clock.cities.push(x));
                self.dirty |= topic::VIEW;
            }
            Act::StickyAdd | Act::StickyDelete(_) | Act::StickyBack | Act::StickyDone(..) | Act::StickyTool(..) | Act::StickyColour(..) | Act::StickyLook(..) => self.stickies(a),
            Act::StickyDay(..) | Act::StickyRing(..) | Act::StickyMonth(_) | Act::StickyTab(_) | Act::StickyWhich(_) | Act::StickyMore => self.stickies(a),
            Act::StickyOnly(_) | Act::StickyTags(_) | Act::StickyTick(..) | Act::StickyList(_) | Act::StickyTag(_) | Act::StickyPin(..) | Act::StickyEvery(..) | Act::StickySound(..) => {
                self.stickies(a)
            }
            Act::StickyPicture(..) | Act::StickySee(_) | Act::StickyOut(..) | Act::StickyLock(..) | Act::StickyRead | Act::StickyCopy(_) => self.stickies(a),
            Act::StickyGo(id) => {
                self.close(false);
                self.go_to_note(id);
            }
            Act::SnippetBack(id) => {
                self.st.end_snippet(id);
                self.open_snippet(id);
                self.dirty |= topic::VIEW;
            }
            Act::Dress(c) => self.dress(Some(c)),
            Act::Undress => self.dress(None),
            Act::StashClear => {
                let gone = self.st.stash.clear();
                self.forget_pictures(gone);
                // Nor may anything stay that could not be read once.
                vault::own().forget_aside(kept::STASH);
            }
            Act::TodoDone(i, text) => {
                if let Some(t) = self.st.todos.get_mut(i).filter(|t| t.text == text) {
                    t.done ^= true;
                }
                self.todos_changed();
            }
            Act::TodoDelete(i, text) => {
                if self.st.todos.get(i).is_some_and(|t| t.text == text) {
                    self.st.todos.remove(i);
                }
                self.todos_changed();
            }
            Act::Agent(id) => {
                if self.st.toast.as_ref().is_some_and(|t| t.to == To::Thread(id.clone())) {
                    self.st.toast = None;
                    self.dirty |= topic::NOTES;
                }
                if let Some(link) = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::link(&r, &id)) {
                    self.act(Act::Url(link), at);
                }
            }
            Act::NoteOpen(id) => {
                let note = self.st.notes.iter().find(|n| n.id == id).or(self.st.toast.as_ref().map(|t| &t.note)).cloned();
                self.dismiss(id);
                match note {
                    Some(notify::Note { link: Some(l), .. }) => self.act(Act::Url(l), at),
                    Some(n) if !n.aumid.is_empty() => self.show(&self.st.sender(&n)),
                    _ => {}
                }
            }
            Act::NoteDismiss(id) => self.dismiss(id),
            Act::CallPress(key, n) if self.st.rings.iter().any(|c| c.key == key) => self.answer_note(&key, Some(n)),
            Act::CallOpen(key) if self.st.rings.iter().any(|c| c.key == key) => self.answer_note(&key, None),
            Act::CallPress(key, n) => self.answer(&key, |c| calls::Cmd::Press(c, n)),
            Act::CallOpen(key) => self.answer(&key, calls::Cmd::Open),
            Act::CallChoose(key, n) => {
                if let Some(c) = self.st.calls.iter_mut().chain(&mut self.st.rings).find(|c| c.key == key) {
                    c.chosen = n.min(c.choices.len().saturating_sub(1));
                    self.dirty |= topic::NOTES;
                }
            }
            Act::NotesClear => {
                self.to.notes(notify::Cmd::Clear);
                self.st.notes.clear();
                self.st.toast = None;
                self.dirty |= topic::NOTES;
            }
            Act::CopyCode => {
                if let Some(c) = self.st.code.clone() {
                    if self.copy_secret(&c.digits) {
                        self.st.code = Some(Code { copied: true, until: Instant::now() + Duration::from_millis(1800), ..c });
                        self.dirty |= topic::PILL;
                    }
                }
            }

            Act::Day(d) => {
                (self.st.day, self.st.events_at) = (d, None);
                self.dirty |= topic::VIEW;
            }
            Act::MoreEvents => {
                self.st.more_events();
                self.dirty |= topic::VIEW;
            }
            Act::Month => {
                self.st.month ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::EventDelete(i, e) => {
                if self.st.own.get(i) == Some(&e) {
                    self.st.own.remove(i);
                }
                self.events_changed();
            }
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::Result(i) => {
                if let Some(h) = self.st.results.get(i).cloned() {
                    self.act(h.act, at);
                }
            }

            Act::Session(s) => {
                self.close(false);
                self.save();
                match s {
                    Session::Lock => util::session::lock(),
                    Session::Sleep => util::session::sleep(),
                    Session::SignOut => util::session::sign_out(),
                    Session::Restart => util::session::restart(),
                    Session::ShutDown => util::session::shut_down(),
                }
            }

            Act::Wifi(on) => {
                self.st.net.wifi = Some(on);
                let _ = self.to.net.send(net::Cmd::WifiPower(on));
                if on {
                    self.after(Tick::Rescan, 0);
                }
                self.dirty |= topic::NET;
            }
            Act::RefreshWifi => self.after(Tick::Rescan, 0),
            Act::Bluetooth(on) => {
                self.st.net.bluetooth = Some(on);
                let _ = self.to.net.send(net::Cmd::BluetoothPower(on));
                self.dirty |= topic::NET;
            }
            Act::Connect(ssid, ask) => {
                if ask {
                    self.st.drafts.insert(Field::WifiPassword, TextBox::default());
                    self.st.wifi_ask = Some(ssid);
                    self.set_field(Some(Field::WifiPassword));
                    self.dirty |= topic::VIEW;
                } else {
                    self.st.wifi_ask = None;
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, None));
                }
            }
            Act::Disconnect => {
                let _ = self.to.net.send(net::Cmd::Disconnect);
            }
            Act::Output(id) => {
                self.st.sound.device.clone_from(&id);
                let _ = self.to.audio.send(audio::Cmd::Device(id));
                self.dirty |= topic::SOUND;
            }
            Act::Mixer => {
                self.st.mixer ^= true;
                let _ = self.to.audio.send(audio::Cmd::Watch(self.st.mixer));
                self.dirty |= topic::SOUND;
            }
            Act::Mute => {
                self.st.sound.muted ^= true;
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.dirty |= topic::SOUND;
            }
            Act::MuteApp(exe, on) => {
                for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe == exe) {
                    s.muted = on;
                }
                let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, on));
                self.dirty |= topic::SOUND;
            }
            Act::Mode(m) => {
                self.st.mode = Some(m);
                let _ = self.to.power.send(power::Pick::Mode(m));
                self.dirty |= topic::POWER;
            }
            Act::Plan(id) => {
                self.st.plans.iter_mut().for_each(|p| p.active = p.id == id);
                let _ = self.to.power.send(power::Pick::Plan(id));
                self.dirty |= topic::POWER;
            }

            Act::Tray(i) => {
                let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
                if !again {
                    self.tray_click = Some((i, Instant::now()));
                    self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
                }
                self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
            }
            Act::TrayMenu(i) => self.tray_icon(i, at, tray::Click::Right),

            Act::Wallpaper(p) => util::thread("set wallpaper", move || {
                wallpaper::set(&p);
            }),
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            Act::SavePicture(id) => self.save_picture(id),
            Act::Join(l) => {
                self.st.joined = Some((l.clone(), self.st.now));
                self.act(Act::Url(l), at);
            }
            Act::Url(u) => {
                let Some(u) = self.lent(u, false) else { return };
                self.expect();
                self.close(false);
                let shot = u.starts_with("ms-screenclip:");
                let link = self.link.clone();
                util::thread("open", move || {
                    if shot {
                        // Our own panel should not be in the picture.
                        std::thread::sleep(Duration::from_millis(350));
                    }
                    if !util::open(&u) {
                        link.send(jobs::Msg::NotOpened(u));
                    }
                });
            }
            Act::OpenFile(p, folder) => {
                self.expect();
                self.close(false);
                let link = self.link.clone();
                util::thread("open", move || {
                    let now = std::fs::metadata(&p).ok().map(|m| m.is_dir());
                    if !smooth_core::files::opens(&p, folder, now).is_some_and(|p| util::open(&p)) {
                        link.send(jobs::Msg::NotOpened(smooth_core::files::shown(p.trim_end_matches('\\').rsplit('\\').next().unwrap_or(&p))));
                    }
                });
            }
            Act::Reveal(p) => {
                self.expect();
                self.close(false);
                util::thread("open", move || util::reveal(&p));
            }
            Act::Copy(t) => {
                if self.copy(&t) {
                    self.close(true);
                    self.say(tr("Copied"), &t);
                }
            }
            Act::Town(t) => {
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.set_field(None);
                self.set(|c| c.weather.town = Some(t));
            }
            Act::Set(f) => self.set(|c| f.0(c)),
            Act::Startup(d) => self.startup(d),
            Act::Debloat(d) => self.debloat(d),
            Act::Autostart(on) => {
                if let Err(e) = crate::install::set_autostart(on) {
                    self.say(tr("That did not work"), &e.message());
                }
                self.st.autostart = crate::install::autostart();
                self.dirty |= topic::VIEW;
            }
            Act::Claude(to) => {
                let done = if to == Claude::Code { crate::install::claude_setup() } else { crate::install::claude_undo() };
                match &done {
                    Ok(()) if to == Claude::Code => self.say("Claude Code", tr("Connected. The limits appear after its next answer.")),
                    Ok(()) => {}
                    Err(e) => self.say(tr("That did not work"), e),
                }
                if done.is_ok() || to == Claude::Off {
                    self.set(|c| c.ai.claude = to != Claude::Off);
                }
                self.after(Tick::Limits, 0);
                self.st.claude_ready = crate::install::claude_ready();
                self.dirty |= topic::VIEW | topic::LIMITS;
            }
            Act::LookForUpdate => self.look_for_update(),
            Act::Update => {
                if let (Some(r), false) = (self.st.update.newer().cloned(), self.st.update.busy()) {
                    self.st.update.stage = Stage::Fetching(0.0);
                    self.dirty |= topic::UPDATE;
                    crate::update::fetch(&self.link, r, self.run.trial);
                }
            }
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Quit => {
                self.for_good = true;
                self.quit();
            }
            Act::Deed(d) => self.deed(d),
            Act::Fold(on) => self.fold(on),
            Act::Unstretch => self.unstretch(),
            Act::Undo => self.take_back(true),
            Act::Redo => self.take_back(false),
            Act::Picture(on) => {
                self.st.desk.no_picture = !on;
                self.dirty |= topic::VIEW;
            }
            Act::RestartExplorer => util::thread("explorer", || {
                let mut pids: Vec<u32> = taskbar::explorer_bars().into_iter().map(wins::pid).collect();
                pids.dedup();
                for p in pids {
                    wins::end(p);
                }
                // Windows usually starts it again by itself.
                std::thread::sleep(Duration::from_secs(3));
                if taskbar::explorer_bars().is_empty() {
                    util::run(&util::explorer().to_string_lossy(), "", false);
                }
            }),
        }
    }

    fn windows_of(&self, id: &str, monitor: isize) -> Vec<isize> {
        self.st.windows_on(id, monitor).iter().map(|w| w.hwnd).collect()
    }
    /// A click on an app: start it, bring it forward, put it away, or go to its next window.
    fn app(&mut self, id: &str, monitor: isize) {
        let w = self.windows_of(id, monitor);
        let front = w.iter().position(|h| *h == self.st.active);
        let away = front.is_some_and(|i| self.st.wins.iter().any(|x| x.hwnd == w[i] && x.minimized));
        let Some(first) = w.first().copied() else {
            return self.launch(id.to_string(), false);
        };
        match front.filter(|_| !away) {
            Some(i) if w.len() == 1 => {
                self.close(false);
                self.poke(id, Poke::Dip);
                wins::minimize(w[i]);
            }
            Some(_) => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                // The one at the very back comes next, so clicking again goes through all of them.
                wins::activate(*w.last().unwrap());
            }
            None => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                wins::activate(first);
            }
        }
    }
    /// A click on something an app said: bring it forward. Unlike a click on its icon, this never puts it away.
    pub fn show(&mut self, id: &str) {
        // On whatever screen it is.
        let all: Vec<isize> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| w.hwnd).collect();
        let Some(w) = smooth_core::tasks::to_show(&all, self.st.active) else {
            return self.launch(id.to_string(), false);
        };
        self.close(false);
        self.poke(id, Poke::Hop(STEP));
        wins::activate(w);
    }
    fn launch(&mut self, id: String, admin: bool) {
        self.expect();
        self.close(false);
        self.starts(&id);
        util::thread("launch", move || {
            apps::launch(&id, admin);
        });
    }
    fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus });
        self.timer_changed();
        if self.panel() == Some(&What::Start) {
            self.close(true);
        }
    }
    fn dismiss(&mut self, id: u32) {
        if id != 0 {
            self.to.notes(notify::Cmd::Remove(id));
            self.st.notes.retain(|n| n.id != id);
        }
        if self.st.toast.as_ref().is_some_and(|t| t.note.id == id) {
            self.st.toast = None;
        }
        self.dirty |= topic::NOTES;
    }
    fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i).cloned(), self.screen(at.monitor)) {
            let point = |x: f32, y: f32| (screen.m.x + (x * screen.scale).round() as i32, screen.m.y + (y * screen.scale).round() as i32);
            let (x, y) = point(at.x, at.y);
            let ((left, top), (right, bottom)) = (point(at.from.x, at.from.y), point(at.from.right(), at.from.bottom()));
            // Some programs open their menu with the left button too.
            if c == tray::Click::Right || self.shown.panel.is_none() {
                self.begin_tray_menu(screen.input, t.hwnd, tray::owner_pid(&t));
            }
            tray::click(&t, c, x, y, RECT { left, top, right, bottom });
        }
    }
    /// For a code to sign in with: the list of Windows does not keep it, and it does not go to other computers.
    fn copy_secret(&self, t: &str) -> bool {
        self.run.hands_off || clipboard::write_secret(self.link_host(), t)
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        clipboard::write(self.link_host(), &clipboard::Clip::Text(t.into()))
    }
    fn todos_changed(&mut self) {
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    fn events_changed(&mut self) {
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    /// Enter in a field, or the button next to it.
    pub fn submit(&mut self, f: Field) {
        let text = self.st.draft(f).trim().to_string();
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::Search | Field::Filter | Field::Clips => {}
            Field::SnippetName => self.set_field(Some(Field::Snippet)),
            Field::Snippet => self.save_snippet(),
            Field::Sticky(_) | Field::StickyFind => {}
            Field::StickyTime(_) => self.set_field(None),
            Field::City => {
                if let Some((x, _)) = crate::views::settings::cities(&self.st).into_iter().next() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.clock.cities.push(x));
                }
            }
            Field::Ahead => {
                let today = self.st.today();
                match quickadd::parse(&text, today, today).filter(|e| e.day > today) {
                    Some(e) => {
                        clear(self);
                        self.set_field(None);
                        self.set(|c| {
                            c.clock.days.push(Ahead { name: e.title, on: e.day });
                            c.clock.days.sort_by_key(|x| x.on);
                        });
                    }
                    None => self.say(tr("Write the day too"), tr("Such as: Holiday 12 March")),
                }
            }
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                // On another day's page a day has to be named only to mean a different one.
                let page = if f == Field::Agenda { self.st.day } else { today };
                let Some(e) = quickadd::parse(&text, today, page) else { return };
                let day = e.day;
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day });
                        self.todos_changed();
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent::new(e.title, day, m));
                        self.events_changed();
                        if f == Field::Todo {
                            (self.st.day, self.st.events_at) = (day, None);
                        }
                    }
                }
                clear(self);
            }
            Field::Timer => {
                if let Some(s) = quickadd::duration(&text) {
                    clear(self);
                    self.set_field(None);
                    self.timer(s, false);
                }
            }
            Field::WifiPassword => {
                if let Some(ssid) = self.st.wifi_ask.take() {
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, Some(self.st.draft(f).to_string())));
                }
                clear(self);
                self.set_field(None);
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().filter(|_| self.st.towns_for == text.trim()).cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Calendar => {
                let url = text.replacen("webcal://", "https://", 1);
                if url.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if url.starts_with("https://") {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                }
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim().trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            Field::Find => {}
            Field::Game => {
                let mut new = false;
                self.set(|c| new = c.games.add(&text));
                if new {
                    clear(self);
                    self.set_field(None);
                } else if !text.is_empty() {
                    self.say(tr("That one is there already"), &text);
                }
            }
            Field::Name
            | Field::Font
            | Field::ClockFont
            | Field::ClockColor
            | Field::ClockBack
            | Field::Github
            | Field::Folder
            | Field::Profile(_)
            | Field::Hours(_)
            | Field::Layout(_)
            | Field::ButtonName(_)
            | Field::ButtonDoes(_) => self.set_field(None),
        }
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::StickyTime(id) => self.note_time(id, &t),
            Field::Name => self.set(|c| c.general.name = t),
            Field::Font => self.set(|c| c.look.font = t),
            Field::ClockFont => self.set(|c| c.clock.font = t),
            Field::ClockColor | Field::ClockBack => {
                let own = smooth_core::color::Color::parse(&t).map(|c| c.hex());
                let was = if f == Field::ClockColor { &self.st.cfg.clock.color } else { &self.st.cfg.clock.back };
                if own.is_none() && !(t.is_empty() && was.starts_with('#')) {
                    if !t.is_empty() {
                        self.say(tr("This is not a colour"), tr("Write it like #ff8800"));
                    }
                    // It says again what counts.
                    self.st.field = None;
                    return self.fill_fields();
                }
                let own = own.unwrap_or_default();
                self.set(|c| *(if f == Field::ClockColor { &mut c.clock.color } else { &mut c.clock.back }) = own);
            }
            Field::Github => {
                // A pasted address of the profile is fine too.
                let name = t.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("").to_string();
                self.set(|c| c.feeds.github = name)
            }
            Field::Profile(id) => self.set(|c| c.profiles.get_mut(id).into_iter().for_each(|p| p.name.clone_from(&t))),
            Field::Layout(id) => self.set(|c| c.windows.layouts.iter_mut().filter(|l| l.id == id && !t.is_empty()).for_each(|l| l.name.clone_from(&t))),
            Field::ButtonName(id) => self.set(|c| c.bar.buttons.iter_mut().filter(|b| b.id == id).for_each(|b| b.name.clone_from(&t))),
            Field::ButtonDoes(id) => {
                let Some(was) = self.st.cfg.bar.buttons.iter().find(|b| b.id == id).cloned() else { return };
                let var = |n: &str| std::env::var(n).ok();
                let there = |p: &str| std::path::Path::new(&smooth_core::buttons::expand(p, var)).exists();
                let app = |n: &str| self.st.apps.iter().find(|a| a.name.to_lowercase() == n.to_lowercase()).map(|a| a.id.clone());
                // An app is written by its name, so the same name means the same app.
                let same = was.does == smooth_core::buttons::Does::App && self.st.app_name(&was.target) == t;
                let (does, target) = smooth_core::buttons::understand(&t, there, app).unwrap_or_default();
                if !same {
                    self.set(|c| c.bar.buttons.iter_mut().filter(|b| b.id == id).for_each(|b| (b.does, b.target) = (does, target.clone())));
                }
                self.st.field = None;
                self.fill_fields();
            }
            Field::Hours(id) => {
                let was = self.st.cfg.profiles.get(id).map(|p| format!("{} – {}", self.st.clock(p.from as i64), self.st.clock(p.to as i64)));
                if t.is_empty() || was.is_some_and(|w| w == t) {
                    self.st.field = None;
                    return self.fill_fields();
                }
                let hours = smooth_core::profiles::hours(&t);
                if hours.is_none() {
                    self.say(tr("These hours are not clear"), tr("Write them like 9:00 – 17:00"));
                }
                self.set(|c| c.profiles.get_mut(id).zip(hours).into_iter().for_each(|(p, h)| (p.from, p.to) = h));
                // It says how that was understood, or what counts if it was not.
                self.st.field = None;
                self.fill_fields();
            }
            _ => {}
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(smooth_core::color::Color, i32, i32, bool)>) {
        self.shown.picker = None;
        self.dirty |= topic::VIEW;
        let Some((c, x, y, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            self.keep(StashKind::Text(hex.clone()));
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex, x, y);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain(|e| e.start > old);
    }
}
