//! The mouse and the keyboard.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::layout;
use crate::overlay::{Cargo, Panel, Side, Slot};
use crate::state::*;
use crate::surface::{Place, Poke};
use crate::ui::{draw_sprite, Drawn, Role};
use crate::uia::Ask;
use crate::views::topic;
use crate::win::{self, Button, Ev};
use smooth_compose::Bitmap;
use smooth_core::config::{Bar, Floating, Folder, Island};
use smooth_core::edit::{Move, TextBox};
use smooth_core::i18n::{backwards, tr};
use smooth_core::layout::{aim, drop_index, nearest, Aim};
use smooth_core::tasks::{put_at, put_with};
use smooth_core::through::{Over, Step, REST};
use smooth_core::undo::Undo;
use smooth_core::{rect, Rect};
use smooth_platform::{audio, clipboard, keys, taskbar, util, wins};
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// What the held mouse button is doing. Screens are given by their input window.
pub enum Grab {
    None,
    /// Pressed on a place; it counts when released on the same one.
    Press {
        win: isize,
        slot: Slot,
        place: Place,
        label: String,
        act: Act,
        button: Button,
        x: f32,
        y: f32,
        drag: Option<String>,
        take: Option<u64>,
    },
    /// The slider and its box, and whether it is one of the thick ones.
    Slide(Slide, Rect, bool),
    Text(Field, Slot),
    /// Choosing words in a picture.
    Words(crate::reading::Choosing),
    /// An app being moved along the bar.
    App(String, isize),
    /// An app that has left the panel with those that found no room on the bar, or come to it.
    Loose(LooseApp),
    /// An island while the bar is being arranged, and how far its middle is from the pointer.
    Island(Island, (f32, f32)),
    /// One of its ends is pulled, the further one if that is set, from that point along the bar, and how long the island can and would be.
    Pull(Island, bool, f32, (f32, f32)),
    /// A window hanging on the pointer by its picture.
    Window,
    /// The small widget, and how far its upper right corner is from the pointer.
    Gadget(i32, i32),
    /// It is pulled larger or smaller by these edges, the left and the lower one, and how far they are from the pointer.
    Stretch((bool, bool), (i32, i32)),
    /// A tray icon on its way to the bar, along it, or away from it.
    Tray(TrayDrag),
    /// A sticky note on its way to another place among them.
    Note(u32),
}
/// The button is down on an island, which can be taken if it stays there.
pub struct Hold {
    win: isize,
    island: Island,
    /// Where it was pressed.
    x: f32,
    y: f32,
}
/// The bar as it was before something on it was dragged, and where everything was on each screen.
pub struct Lifted {
    bar: smooth_core::config::Bar,
    rows: Vec<Vec<(Island, Rect)>>,
}
pub struct TrayDrag {
    key: String,
    look: Option<Rc<Bitmap>>,
    /// Whether it was taken from the bar, and what was there then.
    from_bar: bool,
    pins: Vec<String>,
    order: Vec<Island>,
}
pub struct LooseApp {
    id: String,
    look: Option<Rc<Bitmap>>,
    win: isize,
    /// The apps as they were, for when it is let go somewhere else.
    order: Vec<String>,
    folders: Vec<Folder>,
    /// Since when it is over the three dots.
    dots: Option<Instant>,
}

/// Pointer travel that turns a click into a drag.
const APP_DRAG: f32 = 5.0;
const TAKE_DRAG: f32 = 6.0;
/// For how long an island is held until it can be moved, in milliseconds.
const HOLD: u64 = 420;
/// This close to the middle of another app, the one on the pointer goes into a folder with it.
const ONTO: f32 = 13.0;
/// How long an app rests on the three dots until the panel behind them opens.
const DOTS: Duration = Duration::from_millis(350);
/// How far from the bar the pointer is not on it any more.
const HOLD_AWAY: f32 = 40.0;
/// How large a tray icon is on the pointer.
const TRAY_SIZE: f32 = 24.0;
/// How far from the bar an icon has left it.
const TRAY_AWAY: f32 = 40.0;
/// A click on a preview may be a hurried one.
const WINDOW_DRAG: f32 = 14.0;

impl App {
    pub fn index(&self, win: isize) -> Option<usize> {
        self.screens.iter().position(|s| s.input == win)
    }

    pub fn input(&mut self, e: Ev) {
        match e {
            Ev::Move(h, x, y) => self.moved(h, x, y),
            Ev::Leave(h) => {
                // Automatic checks only pretend to have a pointer, so Windows says it is not here.
                if matches!(self.grab, Grab::None) && !self.run.hands_off {
                    if let Some(n) = self.index(h) {
                        self.point(n, None);
                        self.choosing();
                    }
                }
            }
            Ev::Press(h, b, x, y) => self.press(h, b, x, y),
            Ev::Release(h, b, x, y) => self.release(h, b, x, y),
            // Letting go ourselves also reports this, perhaps after the next press.
            Ev::Lost if !win::captured() => self.let_go(),
            Ev::Wheel(h, d, x, y) => self.wheel(h, d, x, y),
            Ev::Key(k) => self.key_down(k),
            Ev::Char(c) => self.typed(c),
            Ev::Ime(ime) => self.ime(ime),
            _ => {}
        }
    }

    // The mouse.

    /// The pointer moved on screen `n`; if the bar is away, see whether it is being called.
    fn at_the_edge(&mut self, n: usize) {
        // What is full screen has the edge to itself: a video has buttons there, and in a game the
        // pointer goes anywhere without being seen.
        if self.screens[n].side == Side::Here || self.waiting(Tick::Reveal) || self.covered.contains(&self.screens[n].m.id) {
            return;
        }
        // While the bar is away, a panel in the middle of the screen hears the pointer too.
        if !self.at_edge(&self.screens[n]) {
            return;
        }
        let (x, y) = self.screens[n].desktop_point(self.last.0, self.last.1);
        let at = self.st.cfg.bar.edge.along(x, y);
        self.screens[n].touched(&self.st, self.motion, at);
        self.after(Tick::Reveal, 30);
    }
    fn moved(&mut self, h: isize, sx: i32, sy: i32) {
        let Some(n) = self.index(h) else { return };
        let pos = (sx, sy);
        self.last = pos;
        if self.switch_cursor.is_some() && pointer_moved(&mut self.switch_cursor, pos) && matches!(self.hover, Some((_, Slot::Sheet, _))) {
            // Re-evaluate hover if a synthetic move already cached the spot under the still cursor.
            self.hover = None;
        }
        if matches!(self.grab, Grab::Window) {
            return self.haul();
        }
        if let Grab::Gadget(dx, dy) = self.grab {
            return self.carry_widget((sx + dx, sy + dy), pos);
        }
        if let Grab::Stretch(edges, (dx, dy)) = self.grab {
            return self.stretch(edges, (sx + dx, sy + dy));
        }
        if matches!(self.grab, Grab::Tray(_)) {
            return self.drag_tray();
        }
        if matches!(self.grab, Grab::Loose(_)) {
            return self.drag_loose();
        }
        self.at_the_edge(n);
        let (x, y) = self.screens[n].desktop_point(sx, sy);
        match &self.grab {
            Grab::None => {
                self.point(n, Some((x, y)));
                if self.run.role.floats() {
                    let writes = matches!(self.hover, Some((_, s, Some(p))) if self.screens[n].spot(s, p).is_some_and(|(s, _)| s.role == Role::Field));
                    self.show_edge(x, y, writes);
                } else if let Some((_, _, _)) = self.end_under(n, (x, y)) {
                    win::cursor(if self.st.cfg.bar.edge.upright() { win::Cursor::Tall } else { win::Cursor::Wide });
                } else if self.st.arranging {
                    win::cursor(win::Cursor::Arrow);
                }
                self.point_clip();
            }
            Grab::Press { slot, place, x: px, y: py, take: Some(id), button: Button::Left, .. } => {
                if (x - px).hypot(y - py) > TAKE_DRAG {
                    let (id, slot, place, scale) = (*id, *slot, *place, self.screens[n].scale);
                    self.hold = None;
                    self.grab = Grab::None;
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                    self.point(n, None);
                    self.take_out(id, scale);
                }
            }
            Grab::Press { slot, place, act: Act::Tray(i), drag: Some(key), button: Button::Left, x: px, y: py, .. } => {
                if (x - px).hypot(y - py) > APP_DRAG {
                    let (slot, place, i, key) = (*slot, *place, *i, key.clone());
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                    self.lift_tray(n, slot, i, key);
                }
            }
            Grab::Press { slot, place, x: px, y: py, drag, button, .. } => {
                let far = (x - px).hypot(y - py);
                if *button != Button::Left {
                    return;
                }
                match (slot, drag.clone()) {
                    // The three dots and the button of Start: the whole list of apps.
                    (Slot::Bar(i), None) if far > APP_DRAG && self.st.arranging => {
                        let (i, place, px, py) = (*i, *place, *px, *py);
                        self.feel(n, Slot::Bar(i), place, None);
                        if let Some(r) = self.screens[n].island(i) {
                            self.take_island(i, r, (px, py));
                            self.moved(h, sx, sy);
                        }
                    }
                    (Slot::Bar(Island::Apps), Some(id)) if far > APP_DRAG && self.st.arranging => {
                        let place = *place;
                        self.feel(n, Slot::Bar(Island::Apps), place, None);
                        self.loosen(n, id);
                    }
                    (Slot::Bar(Island::Apps), Some(key)) if far > APP_DRAG => {
                        let place = *place;
                        self.hide_tip();
                        self.feel(n, Slot::Bar(Island::Apps), place, None);
                        self.grab = Grab::App(key, h);
                        self.drag_app(n, self.st.cfg.bar.edge.along(x, y));
                    }
                    (Slot::Pop, Some(id)) if far > APP_DRAG => {
                        let place = *place;
                        self.feel(n, Slot::Pop, place, None);
                        self.loosen(n, id);
                    }
                    (Slot::Sheet, Some(id)) if far > APP_DRAG => {
                        let (place, id) = (*place, id.parse().unwrap_or(0));
                        self.feel(n, Slot::Sheet, place, None);
                        self.set_field(None);
                        self.grab = Grab::Note(id);
                        self.st.desk.notes.over = Some(id);
                        self.dirty |= topic::VIEW;
                    }
                    (Slot::Sheet, None) if far > APP_DRAG && self.st.desk.folded && self.run.role.folds() => {
                        let place = *place;
                        self.feel(n, Slot::Sheet, place, None);
                        self.lift_widget(n, (sx, sy));
                    }
                    (Slot::Pop, None) if far > WINDOW_DRAG && matches!(self.panel(), Some(What::Windows(_))) => {
                        let (place, px, py) = (*place, *px, *py);
                        let Some((Act::Window(win), r)) = self.screens[n].spot(Slot::Pop, place).map(|(s, r)| (s.act.clone(), r)) else { return };
                        let home = self.screens[n].nest(&self.st).unwrap_or_default();
                        self.feel(n, Slot::Pop, place, None);
                        self.close(false);
                        self.point(n, None);
                        // An earlier press does not count.
                        util::pressed(VK_ESCAPE);
                        self.grab = Grab::Window;
                        self.shown.cargo = Some(Cargo { win, at: self.last, grip: (px - r.x, py - r.y), home, to: None, on: None });
                        self.haul();
                    }
                    _ => {}
                }
            }
            Grab::Slide(s, r, thick) => {
                let (s, r, thick) = (s.clone(), *r, *thick);
                self.slide(&s, r, thick, x);
            }
            Grab::Text(f, slot) => {
                let (f, slot) = (*f, *slot);
                self.place_caret(n, slot, f, (x, y), true);
            }
            Grab::App(id, _) if self.rest_of_apps(n).or(self.open_folder(n).map(|f| f.1)).is_some_and(|r| r.contains(x, y)) => {
                let id = id.clone();
                let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| s.page.held = None);
                self.loosen(n, id);
            }
            Grab::App(..) => self.drag_app(n, self.st.cfg.bar.edge.along(x, y)),
            Grab::Island(i, grip) => {
                let (i, grip) = (*i, *grip);
                self.drag_island(n, i, (x + grip.0, y + grip.1));
            }
            Grab::Pull(i, far, from, lengths) => {
                let (i, far, from, lengths) = (*i, *far, *from, *lengths);
                self.pull_island(n, i, far, layout::along(self.st.cfg.bar.edge, self.screens[n].ctx, (x, y)) - from, lengths);
            }
            Grab::Words(c) => self.drag_words(n, *c, x, y),
            Grab::Note(_) => {
                // Between two of them it stays with the last one.
                let on = self.note_at(n, x, y).or(self.st.desk.notes.over);
                if std::mem::replace(&mut self.st.desk.notes.over, on) != on {
                    self.dirty |= topic::VIEW;
                }
            }
            Grab::Window | Grab::Gadget(..) | Grab::Stretch(..) | Grab::Tray(_) | Grab::Loose(_) => {}
        }
    }

    /// The window on the pointer follows it, and where it would go is marked.
    pub fn haul(&mut self) {
        let Some(mut c) = self.shown.cargo else { return };
        // The keyboard belongs to another program, so nobody tells us about its keys.
        self.later(Tick::Haul, 60);
        if util::pressed(VK_ESCAPE) || !wins::exists(c.win) {
            win::capture(None);
            return self.let_go();
        }
        c.at = self.last;
        let (x, y) = c.at;
        let glass = |s: &crate::overlay::Overlay| {
            let (x, y) = s.point(x - s.m.x, y - s.m.y);
            s.hit(&self.st, x, y).is_some()
        };
        let back = c.home.contains(x as f32, y as f32) || self.screens.iter().any(glass);
        c.on = self.screens.iter().find_map(|s| Some((s.m.id, s.meant(&self.st, &c)?)));
        c.to = match c.on {
            // Between the pictures nothing is meant.
            Some((m, part)) => part.and_then(|p| Some(wins::into(c.win, m, smooth_core::snap::part(wins::space(m)?, p.1)))),
            None if back => None,
            None => wins::landing(c.win, x, y),
        };
        self.shown.cargo = Some(c);
        if self.dirty == 0 {
            // Nothing else has changed, so there is no need to look at everything.
            self.aside();
            for s in &mut self.screens {
                if s.haul(&self.st, self.motion, Some(&c), 0).is_err() {
                    self.dirty |= topic::VIEW;
                }
            }
        }
    }
    fn drop_window(&mut self) {
        self.dirty |= topic::VIEW;
        let Some((win, to, part)) = self.shown.cargo.take().and_then(|c| Some((c.win, c.to?, c.on.is_some()))) else { return };
        let again = part && wins::edges_unknown(win);
        if wins::move_to(win, &to) {
            if again {
                self.settling = Some((win, to.monitor, to.seen));
                self.after(Tick::Settle, 400);
            }
            if !self.run.hands_off {
                wins::front(win);
            }
            self.after(Tick::Windows, 200);
        } else {
            self.say(tr("This window stays where it is"), tr("It runs as administrator, so Windows does not let others move it."));
        }
    }

    /// A window that was hidden is there now, and its edges can be seen.
    pub fn set_edges(&mut self) {
        if let Some((win, monitor, to)) = self.settling.take() {
            if wins::exists(win) && !wins::edges_unknown(win) && !util::pressed(VK_LBUTTON) {
                wins::move_to(win, &wins::into(win, monitor, to));
            }
        }
    }
    /// The pointer is at a point of screen `n`, or has left it.
    pub fn point(&mut self, n: usize, at: Option<(f32, f32)>) {
        let win = self.screens[n].input;
        let hit = at.and_then(|(x, y)| self.screens[n].hit(&self.st, x, y)).filter(|(s, _)| self.shown.menu.is_none() || *s == Slot::Menu).map(|(s, p)| (win, s, p));
        self.pointer = at.map(|(x, y)| (win, x, y));
        let over_apps = matches!(hit, Some((_, Slot::Bar(Island::Apps), _)));
        if hit == self.hover {
            if let (true, Some((x, y))) = (over_apps, at) {
                self.screens[n].lens_to(&self.st, self.st.cfg.bar.edge.along(x, y));
            }
            return;
        }
        let was = std::mem::replace(&mut self.hover, hit);
        // Another surface than before: that one loses its highlight.
        if let Some((w, slot, _)) = was.filter(|w| hit.is_none_or(|h| (h.0, h.1) != (w.0, w.1))) {
            if let Some(k) = self.index(w) {
                let _ = self.screens[k].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, None));
                if let Slot::Bar(i) = slot {
                    self.screens[k].lift(&self.st, i, false, self.motion);
                }
                if slot == Slot::Bar(Island::Apps) {
                    self.screens[k].magnify(&self.st, None, self.motion);
                }
            }
        }
        if let Some((_, slot, place)) = hit {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, place));
            if let (Slot::Bar(i), true) = (slot, was.is_none_or(|w| (w.0, w.1) != (win, slot))) {
                self.screens[n].lift(&self.st, i, true, self.motion);
            }
            if over_apps && !matches!(was, Some((w, Slot::Bar(Island::Apps), _)) if w == win) {
                self.screens[n].magnify(&self.st, at.map(|a| self.st.cfg.bar.edge.along(a.0, a.1)), self.motion);
            }
        }
        let spot = hit.and_then(|(_, s, p)| self.screens[n].spot(s, p?)).map(|(s, _)| s.clone());
        if !self.run.role.floats() {
            let writes = spot.as_ref().is_some_and(|s| s.role == Role::Field || s.act == Act::Reading && at.is_some_and(|(x, y)| self.over_word(n, x, y)));
            win::cursor(if writes { win::Cursor::Text } else { win::Cursor::Arrow });
        }
        // Pointing chooses in the switcher only after the cursor has moved.
        if let (Some(What::Switcher), Some(Act::Window(w))) = (self.panel(), spot.as_ref().map(|s| &s.act)) {
            if self.switch_cursor.is_none() {
                if let Some(i) = self.st.switch.iter().position(|x| x == w).filter(|i| *i != self.st.selected) {
                    self.st.selected = i;
                    self.dirty |= topic::VIEW;
                }
            }
        }
        self.previews(hit, spot.map(|s| (s.act, s.tip)));
    }

    /// Tooltips, and pictures of an app's windows when pointing at it.
    fn previews(&mut self, hit: Option<(isize, Slot, Option<Place>)>, spot: Option<(Act, Option<String>)>) {
        self.hide_tip();
        if self.st.arranging && matches!(hit, Some((_, Slot::Bar(_), _))) {
            return;
        }
        // Whoever has just called the bar is still looking for something, not pointing at it.
        let calling = self.revealed.is_some() && self.screens.iter().any(|s| self.at_edge(s));
        let rest = if calling { 1000 } else { 450 };
        let windows = match &spot {
            Some((Act::App(id), _)) if matches!(hit, Some((_, Slot::Bar(_), _))) => self.st.tasks.iter().find(|t| t.id == *id).filter(|t| !t.windows.is_empty()).map(|t| t.id.clone()),
            _ => None,
        };
        if self.soft {
            let over_it = matches!(hit, Some((_, s, _)) if s == Slot::Pop || matches!(s, Slot::Bar(i) if self.panel().and_then(crate::overlay::panel_owner) == Some(i)));
            match (&windows, self.panel()) {
                (Some(a), Some(What::Windows(b))) if a == b => self.cancel(Tick::Unhover),
                // From one app to the next without waiting.
                (Some(_), Some(What::Windows(_))) => {
                    self.cancel(Tick::Unhover);
                    self.after(Tick::Tip, 60);
                }
                _ if over_it => self.cancel(Tick::Unhover),
                _ => self.after(Tick::Unhover, 260),
            }
            if windows.is_none() && spot.as_ref().is_some_and(|s| s.1.is_some()) {
                self.after(Tick::Tip, rest);
            }
        } else if self.shown.panel.is_none() && matches!(spot, Some((Act::Open(What::Shot), _))) {
            // Long enough for a pointer that only passes by.
            self.after(Tick::Tip, 140);
        } else if windows.is_some() && self.shown.panel.is_none() || windows.is_none() && spot.is_some_and(|s| s.1.is_some()) {
            self.after(Tick::Tip, rest);
        }
    }
    fn hide_tip(&mut self) {
        self.cancel(Tick::Tip);
        if self.shown.tip.take().is_some() {
            self.dirty |= topic::VIEW;
        }
    }
    /// The pointer has rested on something long enough.
    pub fn show_tip(&mut self) {
        let Some((win, slot, Some(place))) = self.hover else { return };
        let Some(n) = self.index(win) else { return };
        if !matches!(self.grab, Grab::None) || self.shown.menu.is_some() {
            return;
        }
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        let mon = self.screens[n].m.id;
        if let (Act::App(id), Slot::Bar(_)) = (&s.act, slot) {
            if self.st.tasks.iter().any(|t| t.id == *id && !t.windows.is_empty()) {
                if self.soft || self.shown.panel.is_none() {
                    self.open_soft(What::Windows(id.clone()), mon, r);
                }
                return;
            }
        }
        if matches!(s.act, Act::Open(What::Shot)) && self.shown.panel.is_none() {
            return self.open_soft(What::Shot, mon, r);
        }
        if let Some(t) = s.tip.filter(|t| !t.is_empty()) {
            if self.soft {
                self.close(false);
            }
            self.shown.tip = Some(Panel { what: What::Tip(t), monitor: mon, from: r });
            self.dirty |= topic::VIEW;
        }
    }

    fn press(&mut self, h: isize, button: Button, sx: i32, sy: i32) {
        let Some(n) = self.index(h) else { return };
        if matches!(self.grab, Grab::Window) {
            // Any other button means "never mind".
            win::capture(None);
            return self.let_go();
        }
        let (x, y) = self.screens[n].desktop_point(sx, sy);
        self.hold = None;
        self.point(n, Some((x, y)));
        self.hide_tip();
        self.show_focus(None);
        let hit = self.screens[n].hit(&self.st, x, y);
        if self.shown.menu.is_some() && !matches!(hit, Some((Slot::Menu, _))) {
            self.close_menu();
            // The menu was in the way of whatever is under it: this click only closed it.
            return;
        }
        if self.run.role.floats() && button == Button::Left {
            if let Some(edges) = self.edge_at(x, y) {
                win::capture(Some(h));
                return self.take_edge(n, edges, (sx, sy));
            }
        }
        let Some((slot, place)) = hit else { return };
        if let (Some((i, far, lengths)), true) = (self.end_under(n, (x, y)), matches!(slot, Slot::Bar(_))) {
            if button == Button::Right {
                // As long as what is on it again.
                return self.set(|c| c.bar.stretch(i, None));
            }
            if button == Button::Left {
                win::capture(Some(h));
                self.lift_row();
                self.grab = Grab::Pull(i, far, layout::along(self.st.cfg.bar.edge, self.screens[n].ctx, (x, y)), lengths);
                return;
            }
        }
        if let (true, Slot::Bar(i)) = (self.st.arranging, slot) {
            // Nothing on it can be used now, but apps and tray icons are taken one by one. Everything else is taken by any part.
            let single = place.and_then(|p| self.screens[n].spot(slot, p)).is_some_and(|(s, _)| s.drag.is_some() || opens(&s.act));
            match (button, self.screens[n].island(i)) {
                (Button::Left, _) if single => {}
                (Button::Left, Some(r)) => {
                    win::capture(Some(h));
                    return self.take_island(i, r, (x, y));
                }
                _ => return,
            }
        }
        if let (Slot::Bar(island), Button::Left, true) = (slot, button, self.is_island(n, slot)) {
            // A call has buttons that matter more.
            if !(island == Island::Pill && self.st.pill() == Pill::Call) {
                win::capture(Some(h));
                self.hold = Some(Hold { win: h, island, x, y });
                self.after(Tick::Hold, HOLD);
            }
        }
        if button == Button::Left && slot == Slot::Pop && place.and_then(|p| self.screens[n].spot(slot, p)).is_some_and(|(s, _)| s.drag.is_some()) {
            if let Some(What::Folder(_) | What::Widget(Island::Apps)) = self.panel() {
                self.hold = Some(Hold { win: h, island: Island::Apps, x, y });
                self.after(Tick::Hold, HOLD);
            }
        }
        let Some((spot, r)) = place.and_then(|p| self.screens[n].spot(slot, p)).map(|(s, r)| (s.clone(), r)) else {
            // On an empty part of the bar the right button still means the bar's menu.
            if self.run.role.floats() && slot == Slot::Sheet {
                let r = self.screens[n].surface(slot).map(|s| s.rect).unwrap_or_default();
                let grip = matches!(self.panel(), Some(What::Clock | What::Battery)) || crate::views::gadget::is_grip(&self.st, r, y);
                if button == Button::Left && grip {
                    win::capture(Some(h));
                    self.lift_widget(n, (sx, sy));
                } else if button == Button::Right {
                    self.open_menu(What::Menu(Menu::Floating(self.run.role)), self.screens[n].m.id, x, y);
                }
            } else if self.is_island(n, slot) && button == Button::Right {
                self.open_menu(What::Menu(Menu::Bar), self.screens[n].m.id, x, y);
            } else {
                self.set_field(self.home_field());
            }
            return;
        };
        let place = place.unwrap();
        // A tray right-click hands focus over on release, after the click is confirmed.
        if button != Button::Right || !matches!(spot.alt, Act::TrayMenu(_)) {
            self.resume_tray_input(h);
        }
        // Using a panel that opened by itself makes it stay, and gives it the keyboard.
        if self.soft && button == Button::Left && matches!(spot.act, Act::Field(_)) {
            self.keep_open(h);
        }
        // Back from another window to one of ours that stayed open.
        if slot == Slot::Sheet && matches!(self.panel(), Some(What::Settings(_) | What::Customize | What::Welcome(_) | What::Words | What::Snippet(_))) && wins::foreground() != h {
            self.keep_open(h);
        }
        // The widget and the clipboard take the keyboard only for writing.
        if self.run.role.writes() && matches!(spot.act, Act::Field(_)) && wins::foreground() != h {
            self.keep_open(h);
        }
        win::capture(Some(h));
        self.grab = match (&spot.act, button) {
            (Act::Slide(s), Button::Left) => {
                let thick = spot.r.h > 26.0;
                self.slide(s, r, thick, x);
                Grab::Slide(s.clone(), r, thick)
            }
            (Act::Reading, Button::Left) => self.press_words(n, x, y),
            (Act::Field(f), Button::Left) => {
                self.set_field(Some(*f));
                self.place_caret(n, slot, *f, (x, y), win::held(VK_SHIFT));
                Grab::Text(*f, slot)
            }
            _ => {
                if button == Button::Left && matches!(slot, Slot::Bar(_)) {
                    self.squeeze(n, slot, true);
                }
                self.feel(n, slot, place, Some((x, y)));
                Grab::Press { win: h, slot, place, label: spot.label.clone(), act: spot.act.clone(), button, x, y, drag: spot.drag.clone(), take: spot.take }
            }
        };
    }
    /// What was pressed gives way and lights up at that point; `None` when it is let go.
    fn feel(&mut self, n: usize, slot: Slot, place: Place, at: Option<(f32, f32)>) {
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            s.page.press(cx, place, at.map(|(x, y)| (x - s.rect.x, y - s.rect.y)))?;
            match s.page.spot(place).and_then(|p| p.pic.as_ref()) {
                Some(key) => s.page.poke(cx, key, if at.is_some() { Poke::Down } else { Poke::Up }),
                None => Ok(()),
            }
        });
    }
    /// A panel that has grown out of an island takes its place, but is not the bar.
    fn is_island(&self, n: usize, slot: Slot) -> bool {
        matches!(slot, Slot::Bar(_)) && matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(_)))
    }
    /// The glass gives way a little under the finger.
    fn squeeze(&mut self, n: usize, slot: Slot, down: bool) {
        let on = if down { self.motion.feedback() } else { self.motion.bounce() };
        let island = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(i)) if *i != Island::Apps);
        // Letting go always counts, whatever the island has become since.
        if !down || island && !self.motion.reduced {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |_, s| s.glass.press(down, on));
        }
    }

    fn release(&mut self, h: isize, button: Button, sx: i32, sy: i32) {
        let Some(n) = self.index(h) else { return };
        if matches!(self.grab, Grab::Window) {
            self.moved(h, sx, sy);
        }
        let (x, y) = self.screens[n].desktop_point(sx, sy);
        let monitor = self.screens[n].m.id;
        let grab = std::mem::replace(&mut self.grab, Grab::None);
        self.hold = None;
        win::capture(None);
        match grab {
            Grab::Press { win, slot, place, label, act, button: b, .. } if win == h && b == button => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
                let hit = self.screens[n].hit(&self.st, x, y);
                let Some((spot, from)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
                // The page may have changed in the meantime; then this is a different button.
                if hit != Some((slot, Some(place))) || spot.label != label || spot.act != act {
                    return;
                }
                if button == Button::Left && spot.act.removes() {
                    let time = Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
                    if again(self.removed, (Instant::now(), sx, sy), time) {
                        return;
                    }
                    self.removed = Some((Instant::now(), sx, sy));
                }
                // As long as everything shakes, things are moved and not used.
                let used = match slot {
                    Slot::Bar(_) => button == Button::Left && opens(&spot.act),
                    _ => button != Button::Left || spot.drag.is_none() || opens(&spot.act),
                };
                if self.st.arranging && !used {
                    return;
                }
                let at = At { monitor, slot, from, x, y };
                match button {
                    Button::Left => self.act(spot.act, at),
                    Button::Right => {
                        // The menu is about this one, so the card next to the results should be too.
                        if let Act::Result(i) = spot.act {
                            self.st.selected = i;
                            self.dirty |= topic::SEARCH;
                        }
                        let act = match (&spot.alt, slot) {
                            (Act::None, _) if self.is_island(n, slot) => Act::Open(What::Menu(Menu::Bar)),
                            (Act::TrayMenu(i), _) if win::held(VK_SHIFT) => {
                                let Some(icon) = self.st.tray.get(*i) else { return };
                                let pid = smooth_platform::tray::owner_pid(icon);
                                let end = (pid != 0 && !wins::is_shell(pid)).then_some(pid);
                                Act::Open(What::Menu(Menu::Tray(end, icon.pin_key.clone())))
                            }
                            _ => spot.alt,
                        };
                        self.act(act, at);
                    }
                    Button::Middle => match spot.act {
                        Act::App(id) if slot == Slot::Bar(Island::Apps) && self.st.cfg.bar.middle_click_closes => self.act(Act::CloseApp(id), at),
                        Act::App(id) => self.act(Act::NewWindow(id), at),
                        Act::Window(w) => self.act(Act::CloseWindow(w), at),
                        _ => {}
                    },
                }
            }
            Grab::Press { slot, place, .. } => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
            }
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::App(id, _) => self.drop_app(n, &id),
            Grab::Island(..) | Grab::Pull(..) => {
                self.lifted = None;
                self.shown.held = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Window => self.drop_window(),
            Grab::Gadget(..) => self.put_widget(),
            Grab::Stretch(..) => self.put_stretch(),
            Grab::Tray(_) => self.drop_tray(),
            Grab::Loose(_) => self.drop_loose(),
            Grab::Note(id) => {
                if let Some(on) = self.st.desk.notes.over.take() {
                    self.put_note(id, on);
                }
            }
            _ => {}
        }
        // What was pressed may have taken the bar off this screen.
        if let Some(n) = self.screens.iter().position(|s| s.m.id == monitor) {
            self.point(n, Some((x, y)));
        }
    }
    /// The button was released where we could not see it.
    pub fn let_go(&mut self) {
        self.hold = None;
        match std::mem::replace(&mut self.grab, Grab::None) {
            Grab::None => {}
            Grab::Press { win, slot, place, .. } => {
                if let Some(n) = self.index(win) {
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                }
            }
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::App(id, win) => {
                if let Some(n) = self.index(win) {
                    self.drop_app(n, &id);
                }
            }
            Grab::Island(..) | Grab::Pull(..) => {
                self.lifted = None;
                self.shown.held = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Window => {
                self.shown.cargo = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Gadget(..) => self.put_widget(),
            Grab::Stretch(..) => self.put_stretch(),
            Grab::Tray(_) => self.drop_tray(),
            Grab::Loose(_) => self.drop_loose(),
            Grab::Text(..) | Grab::Words(_) => {}
            Grab::Note(_) => {
                self.st.desk.notes.over = None;
                self.dirty |= topic::VIEW;
            }
        }
    }

    fn slide(&mut self, s: &Slide, r: Rect, thick: bool, x: f32) {
        // A song goes the same way everywhere.
        let x = if backwards() && *s != Slide::Seek { r.right() - x } else { x - r.x };
        let v = if thick { (x - r.h / 2.0) / (r.w - r.h) } else { x / r.w };
        self.slide_to(s, v.clamp(0.0, 1.0));
    }
    pub fn slide_to(&mut self, s: &Slide, v: f32) {
        match s {
            Slide::Volume => {
                if self.st.sound.muted && v > 0.0 {
                    let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                }
                (self.st.sound.volume, self.st.sound.muted) = (v, false);
                let _ = self.to.audio.send(audio::Cmd::Volume(v));
                self.dirty |= topic::SOUND;
            }
            Slide::App(exe) => {
                for x in self.st.sound.sessions.iter_mut().filter(|x| x.exe == *exe) {
                    x.volume = v;
                }
                let _ = self.to.audio.send(audio::Cmd::Session(exe.clone(), v));
                self.dirty |= topic::SOUND;
            }
            Slide::Brightness(m) => {
                for x in self.st.screens.iter_mut().filter(|x| x.monitor == *m) {
                    x.level = v;
                }
                let _ = self.to.light.send(smooth_platform::power::Cmd::Set(*m, v));
                self.dirty |= topic::SOUND;
            }
            Slide::Seek => {
                if let Some(t) = &mut self.st.track {
                    (t.position, t.at) = (t.duration * v as f64, Instant::now());
                    self.dirty |= topic::MEDIA;
                }
            }
            Slide::Tint => self.set(|c| c.look.tint = 0.3 + 0.65 * v),
            Slide::Gap => self.set(|c| c.bar.gap = (Bar::GAP_MIN + (Bar::GAP_MAX - Bar::GAP_MIN) * v).round()),
            Slide::ClockSize => self.set(|c| c.clock.size = Floating::SIZE_MIN + (Floating::SIZE_MAX - Floating::SIZE_MIN) * v),
            Slide::ClockOpacity => self.set(|c| c.clock.opacity = Floating::OPACITY_MIN + (1.0 - Floating::OPACITY_MIN) * v),
            Slide::IconSize => self.set(|c| c.bar.icon_size = (Bar::ICON_SIZE_MIN + (Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN) * v).round()),
        }
    }
    fn slide_end(&mut self, s: &Slide) {
        // A song is moved once, when the finger lifts.
        if let (Slide::Seek, Some(t)) = (s, &self.st.track) {
            let _ = self.to.media.send(smooth_platform::media::Cmd::Seek(t.position));
        }
    }

    /// `at`: where the pointer is along the bar.
    fn drag_app(&mut self, n: usize, at: f32) {
        let Grab::App(id, _) = &self.grab else { return };
        let id = id.clone();
        let (scale, edge) = (self.screens[n].scale, self.st.cfg.bar.edge);
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| {
            s.page.held = Some(id.clone());
            s.page.carry(&id, at - edge.along(s.rect.x, s.rect.y), edge, scale)
        });
        // The others make room.
        let Some(s) = self.screens[n].surface(Slot::Bar(Island::Apps)) else { return };
        // Counted from where the bar begins.
        let ctx = self.screens[n].ctx;
        let at = if edge.upright() { at } else { layout::along(edge, ctx, (at, 0.0)) };
        let centres: Vec<(String, f32)> = s.page.out.spots.iter().filter_map(|p| Some((p.drag.clone()?, layout::along(edge, ctx, (p.r.cx() + s.rect.x, p.r.cy() + s.rect.y))))).collect();
        let Some(from) = centres.iter().position(|c| c.0 == id) else { return };
        let to = drop_index(&centres.iter().map(|c| c.1).collect::<Vec<_>>(), from, at);
        if to != from {
            let shown: Vec<String> = self.st.tasks_on(self.screens[n].m.id).into_iter().map(|t| t.id).collect();
            put_at(&mut self.st.order, &shown, &self.st.cfg.bar.folders, &id, to);
            self.windows();
        }
    }
    fn drop_app(&mut self, n: usize, _id: &str) {
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| s.page.held = None);
        self.keep_apps();
    }
    /// The pinned apps are remembered as they are now, and so is what is in folders.
    fn keep_apps(&mut self) {
        self.dirty |= topic::APPS;
        let mut bar = self.st.cfg.bar.clone();
        bar.tidy_folders();
        let pins: Vec<String> = self.st.order.iter().filter(|o| self.st.pins().contains(o) || bar.folder_of(o).is_some()).cloned().collect();
        if pins != self.st.pins() {
            bar.pins = Some(pins);
        }
        if bar != self.st.cfg.bar {
            self.set(|c| c.bar = bar);
        }
    }
    /// The folder whose apps are on show on that screen, and where.
    fn open_folder(&self, n: usize) -> Option<(String, Rect)> {
        self.screens[n].surface(Slot::Pop).and_then(|s| match &s.what {
            What::Folder(k) => Some((k.clone(), s.rect)),
            _ => None,
        })
    }
    /// What hangs on the pointer for an app or a folder.
    fn look_of(&self, id: &str) -> Option<Rc<Bitmap>> {
        match crate::views::bar::picture(&self.st, id, 1.0) {
            Drawn::Icon(b, _) => Some(b),
            d => {
                let px = self.gfx.offscreen(96, 96, 96.0 / 32.0, |p| draw_sprite(p, &self.st.pal, &d, rect(0.0, 0.0, 32.0, 32.0))).ok()?;
                Some(Bitmap::new(96, 96, px))
            }
        }
    }
    /// Where the panel with the apps that found no room is, if it is open on that screen.
    fn rest_of_apps(&self, n: usize) -> Option<Rect> {
        self.screens[n].surface(Slot::Pop).filter(|s| s.what == What::Widget(Island::Apps)).map(|s| s.rect)
    }
    /// An app hangs on the pointer from now on, and can go to the bar as well as to that panel.
    fn loosen(&mut self, n: usize, id: String) {
        self.hide_tip();
        self.point(n, None);
        let look = self.look_of(&id);
        self.st.moving = Some(id.clone());
        self.dirty |= topic::APPS;
        // An earlier press does not count.
        util::pressed(VK_ESCAPE);
        self.grab = Grab::Loose(LooseApp { id, look, win: self.screens[n].input, order: self.st.order.clone(), folders: self.st.cfg.bar.folders.clone(), dots: None });
        self.drag_loose();
    }
    /// It takes the place it is over at once, and the others make room.
    pub fn drag_loose(&mut self) {
        let Grab::Loose(l) = &self.grab else { return };
        let (id, look, was) = (l.id.clone(), l.look.clone(), (l.order.clone(), l.folders.clone()));
        let Some(n) = self.index(l.win) else { return };
        self.later(Tick::Haul, 60);
        if util::pressed(VK_ESCAPE) {
            self.st.onto = None;
            self.apps_as(was.0, was.1);
            win::capture(None);
            return self.let_go();
        }
        let (at, size) = (self.last, self.st.cfg.bar.icon_size);
        if let Some(b) = look {
            for s in &mut self.screens {
                let _ = s.hold(self.motion, &b, (size, size), at, 0.0);
            }
        }
        let (s, edge) = (&self.screens[n], self.st.cfg.bar.edge);
        let p = s.desktop_point(at.0, at.1);
        let monitor = s.m.id;
        let spots = |slot: Slot| s.surface(slot).into_iter().flat_map(|f| f.page.out.spots.iter().map(|x| (x, x.r.offset(f.rect.x, f.rect.y))));
        let icons = |slot: Slot| spots(slot).filter_map(|(x, r)| Some((x.drag.clone()?, (r.cx(), r.cy())))).unzip::<_, _, Vec<_>, Vec<_>>();
        let along = |r: Rect| (edge.along(r.x, r.y)..edge.along(r.right(), r.bottom())).contains(&edge.along(p.0, p.1));
        let on_bar = (0.0..=layout::strip(&self.st)).contains(&edge.depth(p, (s.ctx.w, s.ctx.h))) && s.island(Island::Apps).is_some_and(along);
        // A folder does not go into another one.
        let folder = self.open_folder(n).filter(|f| f.1.contains(p.0, p.1) && !Folder::is(&id));
        let mut dots = None;
        let mut onto = None;
        let mut bar = self.st.cfg.bar.clone();
        // Its place among the buttons of the bar and of the panel behind the three dots.
        let mut to = None;
        let mut back = false;
        if let Some((key, _)) = folder {
            let (_, centres) = icons(Slot::Pop);
            bar.put_in(&key, &id, nearest(&centres, p).unwrap_or(0));
        } else if self.rest_of_apps(n).is_some_and(|r| r.contains(p.0, p.1)) {
            to = nearest(&icons(Slot::Pop).1, p).map(|i| s.ctx.apps + i);
        } else if on_bar {
            let (keys, centres) = icons(Slot::Bar(Island::Apps));
            let centres: Vec<f32> = centres.into_iter().map(|c| layout::along(edge, s.ctx, c)).collect();
            let near = if self.st.arranging && !Folder::is(&id) { ONTO } else { 0.0 };
            let own = keys.iter().position(|k| *k == id);
            let more = spots(Slot::Bar(Island::Apps)).find(|(x, _)| x.act == Act::Toggle(What::Widget(Island::Apps)));
            match aim(&centres, own, layout::along(edge, s.ctx, p), near) {
                _ if self.st.arranging && self.rest_of_apps(n).is_none() && more.as_ref().is_some_and(|m| along(m.1)) => dots = Some(more.unwrap().1),
                Aim::Onto(i) => onto = Some(keys[i].clone()),
                // The bar is full, so the last one goes to the others behind the three dots.
                Aim::Place(i) => to = Some(if own.is_none() && more.is_some() { i.min(centres.len().saturating_sub(1)) } else { i }),
            }
        } else {
            back = true;
        }
        let mut order = self.st.order.clone();
        if back {
            (order, bar.folders) = was;
        } else if let Some(to) = to {
            bar.take_out(&id);
            self.folders_as(bar.folders.clone());
            let shown: Vec<String> = self.st.tasks_on(monitor).into_iter().map(|t| t.id).collect();
            put_at(&mut order, &shown, &bar.folders, &id, to);
        }
        if onto != self.st.onto {
            self.st.onto = onto;
            self.dirty |= topic::APPS;
        }
        self.apps_as(order, bar.folders);
        let since = match &mut self.grab {
            Grab::Loose(l) => {
                l.dots = dots.map(|_| l.dots.unwrap_or_else(Instant::now));
                l.dots
            }
            _ => None,
        };
        if since.is_some_and(|t| t.elapsed() >= DOTS) {
            self.open(What::Widget(Island::Apps), Some(monitor), dots);
        }
    }
    /// The apps stand like this from now on.
    fn apps_as(&mut self, order: Vec<String>, folders: Vec<Folder>) {
        self.folders_as(folders);
        if order != self.st.order {
            self.st.order = order;
            self.windows();
        }
    }
    fn folders_as(&mut self, folders: Vec<Folder>) {
        if folders != self.st.cfg.bar.folders {
            self.set(|c| c.bar.folders = folders);
        }
    }
    /// The bar as it was before the last step, or after it again.
    pub fn take_back(&mut self, back: bool) {
        // First whatever hangs on the pointer has to be put down.
        if !matches!(self.grab, Grab::None) {
            return;
        }
        let Some(to) = (if back { self.st.undo.back() } else { self.st.undo.again() }) else { return };
        self.st.order = smooth_core::undo::order_again(&to.order, &self.st.order);
        self.set(|c| c.bar = to.bar);
        self.windows();
        self.dirty |= topic::ALL;
    }
    fn drop_loose(&mut self) {
        self.cancel(Tick::Haul);
        if let (Some(id), Some(with)) = (self.st.moving.clone(), self.st.onto.take()) {
            let mut order = self.st.order.clone();
            put_with(&mut order, &self.st.cfg.bar.folders, &id, &with);
            let mut bar = self.st.cfg.bar.clone();
            bar.join(&id, &with);
            self.apps_as(order, bar.folders);
        }
        self.st.moving = None;
        for s in &mut self.screens {
            s.let_go(self.motion, true);
        }
        self.keep_apps();
    }
    /// Tray icon `i` hangs on the pointer from now on. `slot`: where it was.
    fn lift_tray(&mut self, n: usize, slot: Slot, i: usize, key: String) {
        self.hide_tip();
        self.point(n, None);
        let bar = &self.st.cfg.bar;
        let (pins, order) = (bar.tray_pins.clone(), bar.order.clone());
        let look = self.st.icon(&format!("tray:{i}"));
        self.st.carried = Some(key.clone());
        self.dirty |= topic::TRAY;
        // An earlier press does not count.
        util::pressed(VK_ESCAPE);
        self.grab = Grab::Tray(TrayDrag { key, look, from_bar: slot == Slot::Bar(Island::Tray), pins, order });
        self.drag_tray();
    }
    /// The icon follows the pointer, and the bar shows at once what it would be like.
    pub fn drag_tray(&mut self) {
        let Grab::Tray(t) = &self.grab else { return };
        let (key, look, from_bar) = (t.key.clone(), t.look.clone(), t.from_bar);
        let (pins, order) = (t.pins.clone(), t.order.clone());
        self.later(Tick::Haul, 60);
        if util::pressed(VK_ESCAPE) {
            self.set(|c| (c.bar.tray_pins, c.bar.order) = (pins, order));
            win::capture(None);
            return self.let_go();
        }
        let at = self.last;
        if let Some(b) = look {
            for s in &mut self.screens {
                let _ = s.hold(self.motion, &b, (TRAY_SIZE, TRAY_SIZE), at, 0.0);
            }
        }
        let edge = self.st.cfg.bar.edge;
        let under = self.screens.iter().find(|s| !s.bare && (0..s.m.w).contains(&(at.0 - s.m.x)) && (0..s.m.h).contains(&(at.1 - s.m.y)));
        let deep = under.map(|s| (s, s.desktop_point(at.0, at.1))).map(|(s, p)| (s, p, edge.depth(p, (s.ctx.w, s.ctx.h))));
        let strip = layout::strip(&self.st);
        // A panel that has grown out of the bar covers a part of it.
        let covered = |s: &crate::overlay::Overlay, (x, y): (f32, f32)| s.hit(&self.st, x, y).is_some_and(|(k, _)| !matches!(s.surface(k).map(|f| &f.what), Some(What::Island(_))));
        let mut bar = self.st.cfg.bar.clone();
        match deep {
            Some((s, (x, y), d)) if d <= strip && !covered(s, (x, y)) => {
                let spots = s.surface(Slot::Bar(Island::Tray)).map(|f| (f.rect, &f.page.out.spots[..]));
                let (r, spots) = spots.unwrap_or_default();
                let icons = || spots.iter().filter_map(|p| Some((p.drag.clone()?, layout::along(edge, s.ctx, (p.r.cx() + r.x, p.r.cy() + r.y)))));
                let others: Vec<_> = icons().filter(|i| i.0 != key).collect();
                let mut to = others.iter().filter(|i| i.1 < layout::along(edge, s.ctx, (x, y))).count();
                // What comes after the last one that fits is only counted.
                if spots.iter().any(|p| p.drag.is_none()) && to == others.len() && !icons().any(|i| i.0 == key) {
                    to = to.saturating_sub(1);
                }
                bar.place_tray_pin(&key, &others.into_iter().map(|i| i.0).collect::<Vec<_>>(), to);
            }
            Some((_, _, d)) if d <= strip + TRAY_AWAY && from_bar => {}
            _ if from_bar => bar.tray_pins.retain(|k| *k != key),
            _ => (bar.tray_pins, bar.order) = (pins, order),
        }
        if bar != self.st.cfg.bar {
            self.set(|c| c.bar = bar);
            self.dirty |= topic::TRAY | topic::VIEW;
        }
    }
    fn drop_tray(&mut self) {
        self.cancel(Tick::Haul);
        self.st.carried = None;
        for s in &mut self.screens {
            s.let_go(self.motion, true);
        }
        self.dirty |= topic::TRAY | topic::VIEW;
    }
    /// The button has been down for a while. If that was on an island, all of them can be moved now, and that one hangs on the pointer. Of
    /// the apps and the tray icons it is only the one that is held.
    pub fn held_on(&mut self) {
        let Some(h) = self.hold.take() else { return };
        let Some(n) = self.index(h.win) else { return };
        // Something else has come of it in the meantime: an app that is moved, a slider.
        let pressed = match &self.grab {
            Grab::None => None,
            Grab::Press { win, slot, place, button: Button::Left, drag, act, .. } if *win == h.win => Some((*slot, *place, drag.clone(), act.clone())),
            _ => return,
        };
        if let Some((Slot::Pop, place, Some(id), _)) = pressed {
            // In the panel with some of the apps, which stays open.
            self.feel(n, Slot::Pop, place, None);
            self.st.arranging = true;
            self.st.watch_arranging(false);
            self.dirty |= topic::VIEW;
            return self.loosen(n, id);
        }
        let Some(r) = self.screens[n].island(h.island).filter(|_| self.is_island(n, Slot::Bar(h.island))) else { return };
        let (x, y) = self.screens[n].desktop_point(self.last.0, self.last.1);
        let edge = self.st.cfg.bar.edge;
        let off = if edge.upright() { (r.x - x).max(x - r.right()) } else { (r.y - y).max(y - r.bottom()) };
        if off > HOLD_AWAY {
            return;
        }
        if let Some((slot, place, ..)) = &pressed {
            self.squeeze(n, *slot, false);
            self.feel(n, *slot, *place, None);
        }
        if !self.st.arranging && !matches!(self.panel(), Some(What::Folder(_) | What::Widget(Island::Apps))) {
            self.shake(self.screens[n].m.id);
        }
        self.st.arranging = true;
        self.st.watch_arranging(false);
        self.dirty |= topic::VIEW;
        win::capture(Some(h.win));
        match pressed {
            Some((slot, _, Some(key), Act::Tray(i))) => return self.lift_tray(n, slot, i, key),
            Some((_, _, Some(id), _)) => return self.loosen(n, id),
            _ => {}
        }
        self.take_island(h.island, r, (h.x, h.y));
        if (x - h.x).hypot(y - h.y) > APP_DRAG {
            // Who could not wait does not have to pull again.
            self.moved(h.win, self.last.0, self.last.1);
        }
    }
    /// Everything on the bar shakes from now on, and can be moved.
    pub fn shake(&mut self, monitor: isize) {
        let Some(s) = self.screen(monitor) else { return };
        let r = s.island(Island::Pill).or_else(|| s.island(Island::Apps)).unwrap_or_default();
        let middle = if self.st.cfg.bar.edge.upright() { rect(r.x, s.ctx.h / 2.0, r.w, 0.0) } else { rect(s.ctx.w / 2.0, r.y, 0.0, r.h) };
        self.open(What::Arrange, Some(monitor), Some(middle));
    }
    /// Island `i`, which is at `r`, hangs on the pointer.
    fn take_island(&mut self, i: Island, r: Rect, (x, y): (f32, f32)) {
        self.lift_row();
        self.grab = Grab::Island(i, (r.cx() - x, r.cy() - y));
        self.shown.held = Some((i, (r.cx(), r.cy())));
        self.dirty |= topic::VIEW;
    }
    /// `at`: where its middle is held.
    fn drag_island(&mut self, n: usize, i: Island, at: (f32, f32)) {
        self.shown.held = Some((i, at));
        self.dirty |= topic::VIEW;
        let Some(l) = &self.lifted else { return };
        let bar = l.rows.get(n).and_then(|row| layout::dropped(&l.bar, self.screens[n].ctx, row, i, at));
        self.arrange_as(bar);
    }
    /// Remember where everything is, before one of them is dragged past the others.
    fn lift_row(&mut self) {
        self.lifted = Some(Lifted { bar: self.st.cfg.bar.clone(), rows: self.screens.iter().map(|s| s.row(&self.st)).collect() });
    }
    fn arrange_as(&mut self, bar: Option<smooth_core::config::Bar>) {
        if let Some(bar) = bar.filter(|b| *b != self.st.cfg.bar) {
            self.set(|c| c.bar = bar);
        }
    }
    fn pull_island(&mut self, n: usize, i: Island, far: bool, by: f32, lengths: (f32, f32)) {
        let Some(l) = &self.lifted else { return };
        let bar = l.rows.get(n).and_then(|row| layout::pulled(&l.bar, self.screens[n].ctx, row, i, far, by, lengths));
        self.arrange_as(bar);
        self.dirty |= topic::VIEW;
    }
    /// While everything shakes: the island whose end is at that point, which end it is, and how long it can and would be.
    fn end_under(&self, n: usize, at: (f32, f32)) -> Option<(Island, bool, (f32, f32))> {
        if !self.st.arranging || self.shown.menu.is_some() {
            return None;
        }
        let s = &self.screens[n];
        let Some((Slot::Bar(i), _)) = s.hit(&self.st, at.0, at.1) else { return None };
        let far = layout::end_at(self.st.cfg.bar.edge, s.ctx, s.island(i)?, at)?;
        self.is_island(n, Slot::Bar(i)).then_some(())?;
        Some((i, far, s.lengths(&self.st, i)?))
    }

    fn wheel(&mut self, h: isize, delta: i32, sx: i32, sy: i32) {
        let Some(n) = self.index(h) else { return };
        let (x, y) = self.screens[n].desktop_point(sx, sy);
        let Some((slot, _)) = self.screens[n].hit(&self.st, x, y) else { return };
        let bar = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(Island::Pill | Island::Status)));
        if bar {
            // Fine wheels send many small steps.
            self.turned += delta;
            let steps = self.turned / 60;
            if steps != 0 {
                self.turned -= steps * 60;
                self.volume(steps);
            }
            return;
        }
        if slot == Slot::Sheet && self.panel() == Some(&What::Words) {
            return self.wheel_words(n, delta as f32 / 120.0, x, y);
        }
        let lines = util::wheel_lines();
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            let what = s.what.clone();
            s.page.wheel(cx, &what, delta, lines)
        });
        // Nothing is painted anew, but everything on it is somewhere else.
        crate::uia::publish(self);
        self.hover = None;
        self.point(n, Some((x, y)));
        self.point_clip();
    }
    /// Louder or quieter, and show how much.
    pub fn volume(&mut self, steps: i32) {
        let _ = self.to.audio.send(audio::Cmd::Step(steps));
        self.st.sound.volume = (self.st.sound.volume + steps as f32 / 100.0).clamp(0.0, 1.0);
        if steps > 0 {
            self.st.sound.muted = false;
        }
        self.volume_shown();
    }
    pub fn volume_shown(&mut self) {
        self.st.volume_until = Some(Instant::now() + Duration::from_millis(1500));
        self.dirty |= topic::SOUND | topic::PILL;
    }

    // Text.

    /// The field that has the caret when nothing else does.
    fn home_field(&self) -> Option<Field> {
        match self.panel()? {
            What::Start => Some(Field::Search),
            What::Clips => Some(Field::Clips),
            What::Board if self.active => Some(Field::Clips),
            What::Gadget if self.active => Some(Field::Find),
            _ => None,
        }
    }
    /// The field for what is typed while none has the caret.
    fn next_field(&self) -> Option<Field> {
        match self.panel()? {
            // Whoever just types there is looking for something.
            What::Settings(_) | What::Manager(_) => Some(Field::Find),
            _ => self.home_field(),
        }
    }
    fn composing(&self) -> bool {
        self.st.field.and_then(|f| self.st.drafts.get(&f)).is_some_and(TextBox::composing)
    }
    fn cancel_ime(&mut self) {
        if let Some(f) = self.st.field {
            if let Some(t) = self.st.drafts.get_mut(&f) {
                if t.preedit.take().is_some() {
                    self.dirty |= topic::EDIT;
                }
            }
        }
        if let Some((n, _)) = self.front() {
            win::cancel_ime(self.screens[n].input);
        }
    }
    pub fn set_field(&mut self, f: Option<Field>) {
        if self.st.field == f {
            return;
        }
        self.cancel_ime();
        self.commit_field();
        self.st.field = f;
        if let Some(f) = f {
            let rich = self.st.sheet.rich.clone().filter(|_| f == Field::Snippet);
            let t = self.st.drafts.entry(f).or_insert_with(|| f.with(""));
            if matches!(f, Field::StickyTime(_)) {
                // Whoever goes there writes another one.
                t.select_all();
            }
            self.typing = f.lines().then(|| (f, Undo::default())).map(|(f, mut u)| {
                u.begin(Typed { rich: rich.clone(), ..Typed::of(t, 0) });
                (f, u)
            });
        }
        self.dirty |= topic::EDIT;
    }
    fn place_caret(&mut self, n: usize, slot: Slot, f: Field, (x, y): (f32, f32), select: bool) {
        if self.composing() {
            self.cancel_ime();
        }
        let Some((at, size)) = self.screens[n].surface(slot).and_then(|s| s.page.edit(f).map(|(r, q)| (r.offset(s.rect.x, s.rect.y), q))) else { return };
        let (sh, (family, weight)) = (self.gfx.shared.clone(), self.st.letters(f));
        let x = if backwards() { at.right() - x } else { x - at.x };
        let spans = self.st.spans(f, at.w);
        self.st.sheet.next.clear();
        let Some(t) = self.st.drafts.get_mut(&f) else { return };
        let shown = if f == Field::WifiPassword { "•".repeat(t.len()) } else { t.text.clone() };
        if f.lines() {
            t.place(sh.in_family(family, || sh.in_spans(&spans, || sh.char_in(&shown, size, weight, Some(at.w), (x, y - at.y)))), select);
            self.reveal = select;
        } else {
            t.place(sh.char_at(&shown, size, 400, x), select);
        }
        self.dirty |= topic::EDIT;
    }
    /// The keys that mean something else where there are many lines.
    fn lines_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let Some(f) = self.st.field.filter(|f| f.lines() && self.focus.is_none() && self.shown.menu.is_none()) else { return false };
        match k {
            VK_RETURN if !ctrl => {
                if !self.enter_on_note(f) {
                    self.st.drafts.entry(f).or_insert_with(|| f.with("")).insert("\n");
                }
                self.edited(f);
            }
            VK_Z | VK_Y if ctrl => {
                let back = k == VK_Z && !shift;
                let to = self.typing.as_mut().filter(|t| t.0 == f).and_then(|(_, u)| if back { u.back() } else { u.again() });
                let Some(to) = to else { return true };
                let mut t = f.with(&to.text);
                t.place(to.caret, false);
                self.st.drafts.insert(f, t);
                if f == Field::Snippet {
                    self.st.sheet.set(to.rich);
                }
                self.edited(f);
            }
            VK_B | VK_I | VK_U if ctrl && f == Field::Snippet => {
                use smooth_core::rich::Change;
                let l = self.st.look_of_snippet();
                self.dress(Some(match k {
                    VK_B => Change::Bold(!l.bold),
                    VK_I => Change::Italic(!l.italic),
                    _ => Change::Under(!l.under),
                }));
            }
            VK_UP | VK_DOWN | VK_HOME | VK_END if !ctrl => {
                let Some((n, slot)) = self.front() else { return true };
                let Some((at, size)) = self.screens[n].surface(slot).and_then(|s| s.page.edit(f)) else { return true };
                let ((family, weight), spans) = (self.st.letters(f), self.st.spans(f, at.w));
                self.st.sheet.next.clear();
                let (sh, Some(t)) = (self.gfx.shared.clone(), self.st.drafts.get_mut(&f)) else { return true };
                let caret = |t: &TextBox, at_: usize| sh.in_family(family, || sh.in_spans(&spans, || sh.caret_in(&t.text, size, weight, Some(at.w), at_)));
                let here = caret(t, t.caret);
                let x = t.column.unwrap_or(here.x);
                let (y, last) = (here.cy(), caret(t, t.len()));
                let place = |x: f32, y: f32| sh.in_family(family, || sh.in_spans(&spans, || sh.char_in(&t.text, size, weight, Some(at.w), (x, y))));
                let to = match k {
                    // From the first line to the beginning, and from the last one to the end.
                    VK_UP if here.y < 1.0 => 0,
                    VK_DOWN if here.y > last.y - 1.0 => t.len(),
                    VK_UP => place(x, y - here.h),
                    VK_DOWN => place(x, y + here.h),
                    // Whose letters run against the page begins at its end.
                    _ if (k == VK_HOME) != sh.in_spans(&spans, || sh.against_at(&t.text, t.caret)) => place(0.0, y),
                    _ => place(1e5, y),
                };
                t.place(to, shift);
                t.column = matches!(k, VK_UP | VK_DOWN).then_some(x);
            }
            _ => return false,
        }
        self.reveal = true;
        self.dirty |= topic::EDIT;
        true
    }
    /// Typing into a field; `true` when it changed the text.
    fn edit_key(&mut self, f: Field, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let host = self.link_host();
        if f == Field::Snippet && self.styled_key(k, ctrl, shift) {
            return true;
        }
        let (spans, sh) = (self.st.spans(f, 0.0), self.gfx.shared.clone());
        let t = self.st.drafts.entry(f).or_default();
        let before = t.text.clone();
        // To the left is ahead in a text that runs that way.
        let back = || sh.in_spans(&spans, || sh.backwards_at(&before, t.caret));
        let k = match k {
            VK_LEFT if back() => VK_RIGHT,
            VK_RIGHT if back() => VK_LEFT,
            _ => k,
        };
        if matches!(k, VK_LEFT | VK_RIGHT) && f == Field::Snippet {
            self.st.sheet.next.clear();
        }
        match k {
            VK_LEFT => t.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
            VK_RIGHT => t.go(if ctrl { Move::WordRight } else { Move::Right }, shift),
            VK_HOME => t.go(Move::Start, shift),
            VK_END => t.go(Move::End, shift),
            VK_BACK => t.delete(if ctrl { Move::WordLeft } else { Move::Left }),
            VK_DELETE => t.delete(if ctrl { Move::WordRight } else { Move::Right }),
            VK_A if ctrl => t.select_all(),
            VK_C | VK_X | VK_INSERT if ctrl => {
                let s = t.selected();
                // A password is never copied out.
                if !s.is_empty() && f != Field::WifiPassword {
                    if !clipboard::write(host, &clipboard::Clip::Text(s)) {
                        self.not_copied();
                        return false;
                    }
                    if k == VK_X {
                        t.insert("");
                    }
                }
            }
            VK_V if ctrl => match (f, clipboard::read(host)) {
                (_, Some(clipboard::Clip::Text(s) | clipboard::Clip::Styled(s, _))) => t.insert(&s),
                (Field::Sticky(id), Some(clip)) => {
                    self.paste_on_note(id, &clip);
                    return false;
                }
                _ => {}
            },
            _ => return false,
        }
        self.reveal |= f.lines();
        self.dirty |= topic::EDIT;
        self.st.drafts[&f].text != before
    }
    pub fn ime(&mut self, ime: win::Ime) {
        if self.shown.menu.is_some() {
            return;
        }
        if self.st.field.is_none() {
            self.set_field(self.next_field());
        }
        let Some(f) = self.st.field else { return };
        self.show_focus(None);
        match ime {
            win::Ime::Preedit(s, cursor) => {
                self.st.drafts.entry(f).or_default().set_preedit(&s, cursor);
                if f == Field::Snippet {
                    // What was chosen is gone already.
                    self.st.follow_sheet();
                }
                self.dirty |= topic::EDIT;
            }
            win::Ime::Commit(s) => {
                let changed = !s.is_empty();
                self.st.drafts.entry(f).or_default().commit_preedit(&s);
                self.dirty |= topic::EDIT;
                if changed {
                    self.edited(f);
                }
            }
            win::Ime::End => {
                if let Some(t) = self.st.drafts.get_mut(&f) {
                    if t.preedit.take().is_some() {
                        self.dirty |= topic::EDIT;
                    }
                }
            }
        }
    }
    pub fn typed(&mut self, c: char) {
        if self.key_used || c.is_control() || win::held(VK_CONTROL) && !win::held(VK_MENU) {
            return;
        }
        if self.shown.menu.is_some() {
            return;
        }
        if self.st.field.is_none() {
            // Nothing that is looked for begins with a space.
            self.set_field(self.next_field().filter(|f| *f != Field::Find || c != ' '));
        }
        let Some(f) = self.st.field else { return };
        self.show_focus(None);
        self.st.drafts.entry(f).or_default().insert(c.encode_utf8(&mut [0; 4]));
        self.typed_on_note(f);
        self.dirty |= topic::EDIT;
        self.edited(f);
    }
    /// How the snippet looks has come in, which is no step of its own. `fresh`: there is no way back from here.
    pub fn sheet_settled(&mut self, fresh: bool) {
        let now = self.st.drafts.get(&Field::Snippet).map(|t| Typed { rich: self.st.sheet.rich.clone(), ..Typed::of(t, 0) });
        if let (Some((_, u)), Some(now)) = (self.typing.as_mut().filter(|t| t.0 == Field::Snippet), now) {
            if fresh {
                u.begin(now);
            } else {
                u.amend(now);
            }
        }
        self.reveal = true;
        self.dirty |= topic::EDIT | topic::VIEW;
    }
    /// The text of a field is different now.
    pub fn edited(&mut self, f: Field) {
        if let Field::Sticky(id) = f {
            if self.st.hidden(id) {
                // It was locked a moment ago. What is on it is not what is in the field.
                self.st.drafts.remove(&f);
                return self.st.field = None;
            }
        }
        if matches!(f, Field::Sticky(_) | Field::StickyFind) {
            self.look_again();
        }
        if f == Field::Snippet {
            self.st.follow_sheet();
        }
        let rich = self.st.sheet.rich.clone().filter(|_| f == Field::Snippet);
        if let Some((_, u)) = self.typing.as_mut().filter(|t| t.0 == f) {
            let t = &self.st.drafts[&f];
            let by = u.now().map_or(0, |was| t.text.len() as i64 - was.text.len() as i64);
            u.look(Typed { rich, ..Typed::of(t, by.signum() * i64::from(by.abs() <= 4)) }, Typed::goes_on);
            self.reveal = true;
        }
        match f {
            Field::Search => {
                (self.st.results, self.st.selected) = (crate::search::results(&self.st, self.st.draft(f)), 0);
                crate::jobs::no_files();
                self.later(Tick::Files, 120);
                self.dirty |= topic::SEARCH;
            }
            Field::Town | Field::City => self.later(Tick::Towns, 350),
            Field::Sticky(id) => {
                if self.st.stickies.write(id, &self.st.drafts[&f].text) {
                    self.unsaved.stickies = true;
                    self.after(Tick::Save, 600);
                }
                // It may be taller now.
                self.dirty |= topic::LISTS;
            }
            Field::StickyFind => {
                self.st.desk.notes.pages = 0;
                self.dirty |= topic::LISTS | topic::VIEW;
            }
            Field::Filter => self.filter_switcher(),
            Field::Clips => self.first_clip(),
            Field::Folder => {
                if let Some(What::Folder(key)) = self.panel().cloned() {
                    let name = self.st.draft(f).trim().to_string();
                    self.set(|c| c.bar.folders.iter_mut().filter(|f| f.key() == key).for_each(|f| f.name.clone_from(&name)));
                }
            }
            Field::Find => {
                // The best is at the top.
                if let Some((n, slot)) = self.front() {
                    let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
                        let what = s.what.clone();
                        s.page.scroll(cx, &what, -1e5)
                    });
                }
            }
            _ => {}
        }
    }

    // The keyboard.

    fn key_down(&mut self, k: u16) {
        let k = VIRTUAL_KEY(k);
        self.key_used = false;
        if self.composing() {
            return;
        }
        let (ctrl, shift) = (win::held(VK_CONTROL), win::held(VK_SHIFT));
        if self.shown.panel.is_none() && self.shown.menu.is_none() {
            return;
        }
        let menu = self.shown.menu.is_some();
        let searching = self.panel() == Some(&What::Start) && !self.st.draft(Field::Search).trim().is_empty();
        match k {
            VK_ESCAPE if menu => return self.close_menu(),
            VK_ESCAPE => {
                match self.st.field {
                    Some(f) if !self.st.draft(f).is_empty() && matches!(f, Field::Search | Field::Filter | Field::Clips | Field::Find) => {
                        self.st.drafts.insert(f, TextBox::default());
                        self.dirty |= topic::EDIT;
                        self.edited(f);
                    }
                    Some(Field::WifiPassword) => {
                        self.set_field(None);
                        self.forget_password();
                        self.dirty |= topic::VIEW;
                    }
                    _ => self.close(true),
                }
                return;
            }
            VK_F if ctrl && !menu && matches!(self.panel(), Some(What::Settings(_) | What::Manager(_))) => return self.set_field(Some(Field::Find)),
            _ if self.lines_key(k, ctrl, shift) => return,
            VK_Z | VK_Y if ctrl && self.st.arranging && self.st.field.is_none() => return self.take_back(k == VK_Z && !shift),
            _ if self.clips_key(k, ctrl) || self.words_key(k, ctrl) => return,
            VK_TAB => return self.step(if shift { -1 } else { 1 }),
            VK_UP | VK_DOWN if menu => return self.step(if k == VK_UP { -1 } else { 1 }),
            VK_UP | VK_DOWN if searching && self.focus.is_none() => {
                let n = self.st.results.len().min(crate::views::start::ROWS);
                if n > 0 {
                    self.st.selected = (self.st.selected + if k == VK_UP { n - 1 } else { 1 }) % n;
                    self.dirty |= topic::SEARCH;
                }
                return;
            }
            VK_RETURN if self.focus.is_none() => {
                if searching {
                    let hit = self.st.results.get(self.st.selected).cloned();
                    if let Some(h) = hit {
                        let admin = h.more.iter().find(|m| ctrl && matches!(m.2, Act::Admin(_))).map(|m| m.2.clone());
                        self.act(admin.unwrap_or(h.act), self.keyboard());
                    }
                } else if let Some(f) = self.st.field {
                    self.submit(f);
                } else if let Some(What::Welcome(n)) = self.panel() {
                    let next = if *n < crate::views::welcome::LAST { Act::Open(What::Welcome(n + 1)) } else { Act::Close };
                    self.act(next, self.keyboard());
                }
                return;
            }
            VK_RETURN | VK_SPACE if self.focus.is_some() => {
                self.key_used = true;
                return self.press_focus(false);
            }
            VK_APPS | VK_F10 if (k == VK_APPS || shift) && !menu => return self.press_focus(true),
            _ => {}
        }
        if let (Some(f), None) = (self.st.field, self.focus) {
            if self.edit_key(f, k, ctrl, shift) {
                self.edited(f);
            }
            if !matches!(k, VK_UP | VK_DOWN) {
                return;
            }
        }
        match k {
            VK_LEFT | VK_RIGHT if self.nudge(if (k == VK_LEFT) != backwards() { -0.05 } else { 0.05 }) => {}
            VK_LEFT => self.go(-1.0, 0.0),
            VK_RIGHT => self.go(1.0, 0.0),
            VK_UP => self.go(0.0, -1.0),
            VK_DOWN => self.go(0.0, 1.0),
            _ => {}
        }
    }
    /// An action started from the keyboard happens on the open panel.
    pub fn keyboard(&self) -> At {
        let monitor = self.shown.panel.as_ref().map_or(self.st.monitor, |p| p.monitor);
        let r = self.screens.iter().find(|s| s.m.id == monitor).and_then(|s| s.island(Island::Pill)).unwrap_or_default();
        At { monitor, slot: Slot::Pop, from: r, x: r.cx(), y: r.y }
    }
    /// The surface that has the keyboard.
    pub fn front(&self) -> Option<(usize, Slot)> {
        let p = self.shown.menu.as_ref().or(self.shown.panel.as_ref())?;
        let n = self.screens.iter().position(|s| s.m.id == p.monitor)?;
        let slot = [Slot::Menu, Slot::Sheet, Slot::Pop].into_iter().find(|s| self.screens[n].surface(*s).is_some());
        Some((n, slot.or_else(|| crate::overlay::grows_from(&self.st, &p.what).map(Slot::Bar))?))
    }
    /// Move the focus along the reading order.
    fn step(&mut self, by: isize) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all = s.page.order();
        if all.is_empty() {
            return;
        }
        let now = self.focus.filter(|f| f.1 == slot).and_then(|f| all.iter().position(|p| *p == f.2));
        let next = match now {
            Some(i) => (i as isize + by).rem_euclid(all.len() as isize) as usize,
            None if by < 0 => all.len() - 1,
            // From a field to what comes after it.
            None => {
                let field = self.st.field.and_then(|f| all.iter().position(|p| matches!(s.page.spot(*p).map(|s| &s.act), Some(Act::Field(g)) if *g == f)));
                field.map_or(0, |i| (i + 1) % all.len())
            }
        };
        self.focus_on(n, slot, all[next]);
    }
    /// Move the focus to the nearest place in a direction.
    fn go(&mut self, dx: f32, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all: Vec<(Place, Rect)> = s.page.order().into_iter().filter_map(|p| Some((p, s.page.place(p)?))).collect();
        let here = match self.focus.filter(|f| f.1 == slot).and_then(|f| s.page.place(f.2)) {
            Some(r) => r,
            None => match self.st.field.and_then(|f| s.page.edit(f)) {
                Some((r, _)) => r,
                None => return self.step(1),
            },
        };
        let best = all
            .into_iter()
            .filter_map(|(p, r)| {
                let (ox, oy) = (r.cx() - here.cx(), r.cy() - here.cy());
                let (along, across) = if dx != 0.0 { (ox * dx, (oy.abs() - (r.h + here.h) / 2.0).max(0.0)) } else { (oy * dy, (ox.abs() - (r.w + here.w) / 2.0).max(0.0)) };
                let edge = if dx != 0.0 { along - (r.w + here.w) / 2.0 } else { along - (r.h + here.h) / 2.0 };
                (edge > -4.0 && along > 1.0).then(|| (p, edge.max(0.0) + across * 3.0 + if dx != 0.0 { oy.abs() } else { ox.abs() } * 0.2))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((p, _)) = best {
            self.focus_on(n, slot, p);
        }
    }
    fn focus_on(&mut self, n: usize, slot: Slot, p: Place) {
        let act = self.screens[n].spot(slot, p).map(|s| s.0.act.clone());
        if let Some(Act::Field(f)) = act {
            // A field shows its own caret.
            self.show_focus(None);
            self.set_field(Some(f));
            return;
        }
        if self.st.field.is_some() && self.st.field != self.home_field() {
            self.set_field(None);
        }
        self.show_focus(Some((self.screens[n].input, slot, p)));
    }
    pub fn show_focus(&mut self, f: Option<(isize, Slot, Place)>) {
        if f.is_none() && self.focus.is_none() {
            return;
        }
        if let Some((w, slot, _)) = self.focus.filter(|o| f.is_none_or(|n| (n.0, n.1) != (o.0, o.1))) {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), None));
            }
        }
        self.focus = f;
        self.focus_act = Act::None;
        if let Some((w, slot, p)) = f {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), Some(p)));
                (self.focus_name, self.focus_act) = self.screens[n].spot(slot, p).map(|s| (s.0.label.clone(), s.0.act.clone())).unwrap_or((String::new(), Act::None));
            }
        }
        crate::uia::focused(self);
    }
    fn press_focus(&mut self, menu: bool) {
        let Some((w, slot, p)) = self.focus else { return };
        let Some(n) = self.index(w) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, p).map(|(s, r)| (s.clone(), r)) else { return };
        // Shift+F10 opens the normal menu, never the Shift+right click action (End task).
        if !s.act.same(&s.label, &self.focus_act, &self.focus_name) {
            // It has changed since it was last looked at.
            return;
        }
        self.focus_used = true;
        let act = if menu { s.alt } else { s.act };
        let (x, y) = if matches!(act, Act::Tray(_) | Act::TrayMenu(_)) { r.center_point() } else { (r.x, r.bottom()) };
        self.act(act, At { monitor: self.screens[n].m.id, slot, from: r, x, y });
    }
    /// Arrow keys on a slider change it.
    fn nudge(&mut self, by: f32) -> bool {
        let Some((w, slot, p)) = self.focus else { return false };
        let Some(n) = self.index(w) else { return false };
        let Some((Act::Slide(s), v)) = self.screens[n].spot(slot, p).map(|(s, _)| (s.act.clone(), s.value)) else { return false };
        self.slide_to(&s, (v + by).clamp(0.0, 1.0));
        self.slide_end(&s);
        true
    }
    /// After repainting: places have new numbers or are gone, and pages may be new.
    pub fn check_focus(&mut self) {
        // A list changed under its chrome: a place kept by number would be another control.
        let swapped: Vec<(isize, Slot)> = self.screens.iter_mut().flat_map(|s| s.swapped().into_iter().map(move |slot| (s.input, slot))).collect();
        if let Some((w, slot, p)) = self.focus.filter(|f| swapped.contains(&(f.0, f.1))) {
            // The tab that was pressed is still there, and the keyboard goes on from it.
            let name = self.index(w).and_then(|n| self.screens[n].spot(slot, p)).map(|s| s.0.label.as_str());
            if name != Some(self.focus_name.as_str()) {
                self.show_focus(None);
            }
        }
        if self.hover.is_some_and(|h| swapped.contains(&(h.0, h.1))) {
            self.hover = None;
        }
        if std::mem::take(&mut self.focus_tray) && self.panel() == Some(&What::Quick(Quick::Main)) && self.shown.menu.is_none() {
            if let Some((n, slot)) = self.front() {
                let p = self.screens[n].surface(slot).and_then(|s| first_tray(s.page.order().into_iter().filter_map(|p| Some((p, &s.page.spot(p)?.act)))));
                if let Some(p) = p {
                    self.focus_on(n, slot, p);
                }
            }
        } else if let Some((w, slot, p)) = self.focus {
            let used = std::mem::take(&mut self.focus_used);
            let to = self.index(w).and_then(|n| {
                let page = &self.screens[n].surface(slot)?.page;
                let spots: Vec<_> = page.order().into_iter().filter_map(|p| page.spot(p).map(|s| (p, &s.act, s.label.as_str()))).collect();
                follow(&self.focus_act, &self.focus_name, p, used, &spots)
            });
            self.show_focus(to.map(|p| (w, slot, p)));
        }
        if let (Some((w, x, y)), Grab::None) = (self.pointer, &self.grab) {
            if let Some(n) = self.index(w) {
                let over = self.hover;
                let hit = self.screens[n].hit(&self.st, x, y).map(|(s, p)| (w, s, p));
                if hit == over {
                    if let Some((_, slot, place)) = over {
                        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, place));
                    }
                } else {
                    self.point(n, Some((x, y)));
                }
            }
        }
        if self.st.field.is_some() {
            if let Some((n, slot)) = self.front() {
                let s = &self.screens[n];
                if let Some(r) = s.surface(slot).and_then(|f| Some(f.page.caret()?.offset(f.rect.x, f.rect.y))) {
                    let r = crate::surface::px(r, s.scale);
                    win::caret(s.input, r.x as i32 - s.input_bounds.0, r.y as i32 - s.input_bounds.1, r.h as i32);
                }
            }
        }
    }

    // Keys pressed anywhere, from the hook.

    pub fn key(&mut self, k: keys::Key) {
        use keys::Key;
        let toggle = |a: &mut App, w: What, any: bool| {
            let here = a.here();
            let open = a.shown.panel.as_ref().filter(|_| !a.soft).map(|p| (&p.what, p.monitor));
            match answer(open, &w, here, any) {
                Answer::Close => a.close(true),
                Answer::Open => a.open(w, Some(here), None),
                Answer::Move => {
                    // The keyboard goes back to the same window as before.
                    let before = a.before;
                    a.close(false);
                    a.before = before;
                    a.open(w, Some(here), None)
                }
            }
        };
        match k {
            Key::Win => toggle(self, What::Start, true),
            Key::Search => toggle(self, What::Start, false),
            Key::Clips => toggle(self, What::Clips, false),
            Key::Note => self.ask_notes(crate::notes::NEW),
            Key::Sound => toggle(self, What::Quick(Quick::Sound), false),
            Key::Quick => toggle(self, What::Quick(Quick::Main), false),
            Key::Notifications => {
                if self.panel() == Some(&What::Home) && self.st.tab != Tab::Notes {
                    self.set_field(None);
                    self.st.tab = Tab::Notes;
                    self.open(What::Home, Some(self.here()), None);
                } else {
                    self.st.tab = Tab::Notes;
                    toggle(self, What::Home, false);
                }
            }
            Key::Tray => {
                self.open(What::Quick(Quick::Main), Some(self.here()), None);
                // The icons only have places once Quick settings has been painted.
                self.focus_tray = true;
            }
            Key::App(n, new) => {
                // Counted along the bar of the main screen, whatever the others show.
                let at = At { monitor: self.st.main, ..self.keyboard() };
                if let Some(id) = self.st.tasks_on(at.monitor).get(n).map(|t| t.id.clone()) {
                    if self.st.cfg.bar.folder(&id).is_some_and(Folder::is_pair) {
                        return self.act(Act::Pair(id), at);
                    }
                    if Folder::is(&id) {
                        let w = What::Folder(id);
                        return if self.is_open(&w, at.monitor) { self.close(true) } else { self.open(w, Some(at.monitor), None) };
                    }
                    self.act(if new { Act::NewWindow(id) } else { Act::App(id) }, at);
                }
            }
            Key::VolumeUp => self.volume(2),
            Key::VolumeDown => self.volume(-2),
            Key::Mute => {
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.st.sound.muted ^= true;
                self.volume_shown();
            }
            Key::Switch(back) => {
                if self.st.switch.is_empty() {
                    self.windows();
                    self.switch_all = self.st.wins.iter().map(|w| w.hwnd).collect();
                    self.st.switch = self.switch_all.clone();
                    self.st.selected = 0;
                    self.st.drafts.remove(&Field::Filter);
                    // A quick press switches at once, without showing anything.
                    self.after(Tick::Switcher, 90);
                }
                self.choose(if back { -1 } else { 1 });
            }
            Key::Native(k, shift) => self.native(VIRTUAL_KEY(k), shift),
            Key::SwitchKey(k) => self.switch_key(VIRTUAL_KEY(k)),
            Key::SwitchDone => {
                let to = self.st.switch.get(self.st.selected).copied();
                self.end_switch(to.is_none());
                if let Some(h) = to {
                    wins::activate(h);
                }
            }
        }
    }
    /// What Windows does with Win and a letter. Only asked for when Windows did not get to see the keys.
    fn native(&mut self, k: VIRTUAL_KEY, shift: bool) {
        let windows = |p: std::path::PathBuf| p.to_string_lossy().into_owned();
        let program = match k {
            VK_L => return util::session::lock(),
            VK_UP | VK_DOWN => return wins::resize(wins::foreground(), k == VK_UP),
            VK_S if shift => "ms-screenclip:".into(),
            VK_G => "ms-gamebar:".into(),
            VK_I => "ms-settings:".into(),
            VK_P => windows(util::system("DisplaySwitch.exe")),
            VK_E => windows(util::explorer()),
            VK_R => {
                self.close(false);
                return util::thread("run", || {
                    taskbar::run_dialog();
                });
            }
            VK_D | VK_M => return self.show_desktop(),
            _ => return,
        };
        self.close(false);
        util::thread("open", move || {
            util::run(&program, "", false);
        });
    }
    fn choose(&mut self, by: isize) {
        let n = self.st.switch.len();
        if n > 0 {
            self.st.selected = (self.st.selected as isize + by).rem_euclid(n as isize) as usize;
            self.dirty |= topic::VIEW;
        }
    }
    pub fn open_switcher(&mut self) {
        if keys::SWITCHING.load(Relaxed) && !self.switch_all.is_empty() {
            self.open(What::Switcher, Some(self.here()), None);
        }
    }
    fn end_switch(&mut self, back: bool) {
        if self.panel() == Some(&What::Switcher) {
            self.close(back);
        } else {
            self.clear_switch();
        }
    }
    pub fn clear_switch(&mut self) {
        self.cancel(Tick::Switcher);
        keys::SWITCHING.store(false, Relaxed);
        self.st.switch.clear();
        self.switch_all.clear();
    }
    fn switch_key(&mut self, k: VIRTUAL_KEY) {
        let filter = !self.st.draft(Field::Filter).is_empty();
        match k {
            VK_ESCAPE => return self.end_switch(true),
            VK_LEFT | VK_RIGHT => return self.choose(if (k == VK_LEFT) != backwards() { -1 } else { 1 }),
            VK_UP | VK_DOWN => return self.go_switcher(if k == VK_UP { -1.0 } else { 1.0 }),
            VK_DELETE => {
                if let Some(h) = self.st.switch.get(self.st.selected).copied() {
                    wins::close(h);
                    self.st.wins.retain(|x| x.hwnd != h);
                    self.st.switch.retain(|x| *x != h);
                    self.switch_all.retain(|x| *x != h);
                    self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                    self.dirty |= topic::ALL;
                }
                return;
            }
            VK_RETURN => return self.key(keys::Key::SwitchDone),
            VIRTUAL_KEY(0x31..=0x39) if !filter => {
                let i = (k.0 - VK_1.0) as usize;
                if i < self.st.switch.len() {
                    self.st.selected = i;
                    self.key(keys::Key::SwitchDone);
                }
                return;
            }
            VK_BACK => self.st.drafts.entry(Field::Filter).or_default().delete(Move::Left),
            _ => {
                let c = unsafe { char::from_u32(MapVirtualKeyW(k.0 as u32, MAPVK_VK_TO_CHAR) & 0xffff) };
                let Some(c) = c.filter(|c| c.is_alphanumeric() || *c == ' ') else { return };
                self.st.drafts.entry(Field::Filter).or_default().insert(&c.to_lowercase().to_string());
            }
        }
        self.filter_switcher();
    }
    /// One row up or down.
    fn go_switcher(&mut self, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let chosen = self.st.switch.get(self.st.selected).copied();
        // What is painted may be of a moment ago, when there was another window.
        let window = |s: &crate::ui::Spot| if let Act::Window(h) = s.act { Some(h) } else { None };
        let Some(here) = s.page.out.spots.iter().find(|s| chosen.is_some() && window(s) == chosen).map(|s| s.r) else { return };
        let best = s.page.out.spots.iter().filter(|s| window(s).is_some() && (s.r.y - here.y) * dy > 1.0).min_by(|a, b| {
            let d = |r: &Rect| (r.y - here.y).abs() * 10.0 + (r.cx() - here.cx()).abs();
            d(&a.r).total_cmp(&d(&b.r))
        });
        if let Some(i) = best.and_then(window).and_then(|w| self.st.switch.iter().position(|h| *h == w)) {
            self.st.selected = i;
            self.dirty |= topic::VIEW;
        }
    }
    fn filter_switcher(&mut self) {
        let q = self.st.draft(Field::Filter).trim().to_string();
        let st = &self.st;
        let fits = |h: &isize| {
            let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) else { return false };
            let app = st.owner.get(h).map(|o| st.app_name(o)).unwrap_or_default();
            q.is_empty() || smooth_core::search::score(&q, &app).max(smooth_core::search::score(&q, &w.title)).is_some()
        };
        let v: Vec<isize> = self.switch_all.iter().filter(|h| fits(h)).copied().collect();
        self.st.switch = v;
        self.st.selected = 0;
        self.dirty |= topic::VIEW | topic::EDIT;
        if self.waiting(Tick::Switcher) {
            self.later(Tick::Switcher, 0);
        }
    }

    /// Put a panel that opened by itself under the user's control.
    pub fn keep_open(&mut self, h: isize) {
        self.soft = false;
        self.cancel(Tick::Unhover);
        if !self.run.hands_off {
            let front = wins::foreground();
            if !self.screens.iter().any(|s| s.input == front) {
                self.before = front;
            }
            win::focus(h);
        }
    }

    // Dragging from other programs.

    pub fn dragged(&mut self, h: isize, at: Option<(i32, i32)>, good: bool) {
        let Some(n) = self.index(h) else { return };
        if self.run.role.notes() {
            let on = at.filter(|_| good).and_then(|(sx, sy)| {
                self.last = (sx, sy);
                let (x, y) = self.screens[n].desktop_point(sx, sy);
                self.note_at(n, x, y)
            });
            if std::mem::replace(&mut self.st.desk.notes.over, on) != on {
                self.dirty |= topic::VIEW;
            }
            return;
        }
        let ours = crate::take::OURS.load(std::sync::atomic::Ordering::Relaxed);
        // The pictures of windows are there to be dragged to, whatever it is.
        let concerns = good || matches!(self.panel(), Some(What::Windows(_) | What::Folder(_))) && self.soft;
        match at {
            Some((sx, sy)) => {
                if !ours {
                    self.last = (sx, sy);
                    self.at_the_edge(n);
                }
                let (x, y) = self.screens[n].desktop_point(sx, sy);
                let hit = self.screens[n].hit(&self.st, x, y);
                self.over(n, hit);
                let on_pill = matches!(hit, Some((Slot::Bar(Island::Pill), _)));
                if good && on_pill && self.shown.panel.is_none() && self.st.cfg.home.stash {
                    (self.st.tab, self.st.day) = (Tab::Stash, self.st.today());
                    if let (m, Some(r)) = (self.screens[n].m.id, self.screens[n].island(Island::Pill)) {
                        self.open_soft(What::Home, m, r);
                    }
                }
                if concerns {
                    self.cancel(Tick::Unhover);
                }
            }
            None => {
                self.over(n, None);
                if concerns {
                    self.after(Tick::Unhover, 350);
                }
            }
        }
    }
    /// What is dragged is over this now.
    fn over(&mut self, n: usize, hit: Option<(Slot, Option<Place>)>) {
        let spot = hit.filter(|h| matches!(h.0, Slot::Bar(Island::Apps) | Slot::Pop)).and_then(|(s, p)| self.screens[n].spot(s, p?));
        let over = spot.and_then(|(s, r)| match &s.act {
            Act::App(id) => Some((Over::App(id.clone()), r)),
            Act::Window(w) => Some((Over::Window(*w), r)),
            Act::Toggle(What::Folder(id)) | Act::Pair(id) => Some((Over::Folder(id.clone()), r)),
            _ => None,
        });
        let (what, r) = over.unzip();
        self.through.1 = r.map(|r| (self.screens[n].m.id, r));
        if self.through.0.at(what) {
            self.cancel(Tick::Through);
            if r.is_some() {
                self.after(Tick::Through, REST.as_millis() as u64);
            }
        }
    }
    /// It has rested there long enough.
    pub fn pass_through(&mut self) {
        let Some((monitor, from)) = self.through.1 else { return };
        match self.through.0.rested(|id| self.st.windows_on(id, monitor).iter().map(|w| w.hwnd).collect()) {
            Step::Show(w) => {
                self.close(false);
                wins::activate(w);
            }
            Step::Choose(id) => self.open_soft(What::Windows(id), monitor, from),
            Step::Open(id) => self.open_soft(What::Folder(id), monitor, from),
            Step::Nothing => {}
        }
    }
    pub fn dropped(&mut self, _h: isize, files: Vec<String>, text: Option<String>) {
        use smooth_core::stash::StashKind;
        if self.run.role.notes() {
            return self.dropped_on_notes(files, text);
        }
        if !files.is_empty() {
            self.keep(StashKind::Files(files));
        } else if let Some(t) = text.filter(|t| !t.trim().is_empty()) {
            self.keep(StashKind::Text(t));
        }
        self.after(Tick::Unhover, 1200);
    }
    /// Asked for by a screen reader.
    pub fn asked(&mut self, h: isize, id: usize, (act, name): (Act, String), what: Ask) {
        let Some((slot, place)) = crate::uia::decode(id) else { return };
        let Some(n) = self.index(h) else { return };
        // Whoever asks has looked at an earlier picture. What was meant may have moved, or be gone.
        let same = |s: &Self, p| s.screens[n].spot(slot, p).is_some_and(|x| x.0.act.same(&x.0.label, &act, &name));
        let moved = || self.screens[n].surface(slot)?.page.order().into_iter().find(|p| same(self, *p));
        let Some(place) = Some(place).filter(|p| same(self, *p)).or_else(moved) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        match (what, &s.act) {
            (Ask::Focus, _) => self.focus_on(n, slot, place),
            (Ask::Value(v), Act::Slide(x)) => {
                self.slide_to(x, v);
                self.slide_end(x);
            }
            (Ask::Text(t), Act::Field(f)) => {
                self.set_field(Some(*f));
                self.st.drafts.insert(*f, f.with(&t));
                self.dirty |= topic::EDIT;
                self.edited(*f);
            }
            _ => self.act(s.act, At { monitor: self.screens[n].m.id, slot, from: r, x: r.x, y: r.bottom() }),
        }
    }

    /// Beside the pointer, far enough for its shadow not to change the colour being picked.
    pub fn cursor_tip(&mut self, text: String, x: i32, y: i32) {
        let id = util::monitor_at(x, y);
        let Some(s) = self.screens.iter().find(|s| s.m.id == id) else { return };
        let (ux, uy) = s.point(x - s.m.x, y - s.m.y);
        let side = if ux + 180.0 > s.ctx.w { -90.0 } else { 90.0 };
        self.shown.picker = Some(Panel { what: What::Tip(text), monitor: id, from: rect(ux + side - 20.0, uy + 10.0, 40.0, 20.0) });
        self.dirty |= topic::VIEW;
    }
}

/// A text at one moment, to go back to.
#[derive(Clone, Debug, PartialEq)]
pub struct Typed {
    text: String,
    caret: usize,
    /// How it looks, if that is something of its own.
    rich: Option<std::rc::Rc<smooth_core::rich::Rich>>,
    /// How it came to be: 1 with one more letter, -1 with one less, 0 in any other way.
    by: i64,
}
impl Typed {
    fn of(t: &TextBox, by: i64) -> Typed {
        Typed { text: t.text.clone(), caret: t.caret, rich: None, by }
    }
    /// Whether that belongs to the same step: the next letter of a word, or one more that is deleted.
    fn goes_on(&self, next: &Typed) -> bool {
        let word = || self.caret.checked_sub(1).and_then(|n| self.text.chars().nth(n)).is_some_and(|c| !c.is_whitespace());
        next.by != 0 && next.by == self.by && (next.by < 0 || word())
    }
}
/// What can be opened while everything shakes, to move what is in it.
fn opens(a: &Act) -> bool {
    matches!(a, Act::Toggle(What::Folder(_) | What::Widget(Island::Apps)))
}
/// A second click so soon and in the same spot belongs to a double click. Something else is under it by now.
fn again(last: Option<(Instant, i32, i32)>, now: (Instant, i32, i32), time: Duration) -> bool {
    last.is_some_and(|l| now.0.duration_since(l.0) < time && (now.1 - l.1).abs() < 8 && (now.2 - l.2).abs() < 8)
}
/// Where the keyboard goes after a list has changed: with the thing it was on. If that is gone, to what is in its place, but
/// only if the user has just done that themselves. Otherwise Enter would do something to a thing nobody has chosen.
fn follow(act: &Act, label: &str, at: Place, used: bool, spots: &[(Place, &Act, &str)]) -> Option<Place> {
    let here = spots.iter().find(|s| s.0 == at);
    if here.is_some_and(|s| s.1.same(s.2, act, label)) {
        return Some(at);
    }
    let all = || spots.iter().filter(|s| *act != Act::None && s.1.same(s.2, act, label));
    let moved = all().find(|s| s.2 == label).or(all().next());
    let turned = here.filter(|s| used || s.1.turned(s.2, act, label));
    moved.or(turned).map(|s| s.0)
}

fn first_tray<'a>(mut spots: impl Iterator<Item = (Place, &'a Act)>) -> Option<Place> {
    spots.find_map(|(p, a)| matches!(a, Act::Tray(_)).then_some(p))
}

/// What a key for a panel does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Open,
    Close,
    /// What is open is on another screen than the pointer.
    Move,
}
/// `open`: the panel that is open and its screen. `any`: the key closes every panel, not only its own.
fn answer(open: Option<(&What, isize)>, key: &What, here: isize, any: bool) -> Answer {
    match open {
        Some((w, _)) if !any && w != key => Answer::Open,
        Some((_, screen)) if screen == here => Answer::Close,
        Some(_) => Answer::Move,
        None => Answer::Open,
    }
}

fn pointer_moved(origin: &mut Option<(i32, i32)>, at: (i32, i32)) -> bool {
    match *origin {
        Some(start) if (at.0 - start.0).abs().max((at.1 - start.1).abs()) <= 4 => false,
        Some(_) => {
            *origin = None;
            true
        }
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_taken_back_at_once_and_a_pasted_text_by_itself() {
        let mut t = Field::Snippet.with("");
        let mut u = Undo::default();
        u.begin(Typed::of(&t, 0));
        let mut write = |t: &mut TextBox, s: &str, by: i64| {
            t.insert(s);
            u.look(Typed::of(t, by), Typed::goes_on);
        };
        "one two".chars().for_each(|c| write(&mut t, &c.to_string(), 1));
        write(&mut t, " and pasted", 0);
        for _ in 0..3 {
            t.delete(Move::Left);
            u.look(Typed::of(&t, -1), Typed::goes_on);
        }
        let back: Vec<String> = std::iter::from_fn(|| u.back()).map(|t| t.text).collect();
        assert_eq!(back, ["one two and pasted", "one two", "one ", ""]);
        assert_eq!(u.again().unwrap().text, "one ");
    }
    #[test]
    fn a_double_click_removes_one_thing() {
        let (t, time) = (Instant::now(), Duration::from_millis(500));
        let at = |ms, x| (t + Duration::from_millis(ms), x, 100);
        assert!(!again(None, at(0, 50), time));
        assert!(again(Some(at(0, 50)), at(180, 52), time));
        assert!(!again(Some(at(0, 50)), at(600, 50), time), "a slow second one is meant");
        assert!(!again(Some(at(0, 50)), at(180, 90), time), "and so is one elsewhere");
        assert!(Act::StashDelete(1).removes() && Act::TodoDelete(0, String::new()).removes() && !Act::StashCopy(1).removes());
    }
    #[test]
    fn the_keyboard_stays_with_the_thing_it_was_on() {
        let p = Place::Body;
        let (a, b, new) = (Act::StashDelete(1), Act::StashDelete(2), Act::StashDelete(3));
        let was = [(p(0), &a, "Delete"), (p(1), &b, "Delete")];
        assert_eq!(follow(&b, "Delete", p(1), false, &was), Some(p(1)));
        // Something was copied, and everything moves down.
        let now = [(p(0), &new, "Delete"), (p(1), &a, "Delete"), (p(2), &b, "Delete")];
        assert_eq!(follow(&a, "Delete", p(0), false, &now), Some(p(1)));
        // It is gone: by itself, or because somebody has pressed Enter on it.
        assert_eq!(follow(&a, "Delete", p(0), false, &[(p(0), &b, "Delete")]), None);
        assert_eq!(follow(&a, "Delete", p(0), true, &[(p(0), &b, "Delete")]), Some(p(0)));
        assert_eq!(follow(&b, "Delete", p(1), true, &[(p(0), &a, "Delete")]), None);
        let (join, leave) = (Act::Connect("Home".into(), false), Act::Disconnect);
        assert_eq!(follow(&join, "Home", p(0), false, &[(p(0), &leave, "Home")]), Some(p(0)));
        assert_eq!(follow(&join, "Home", p(0), false, &[(p(0), &leave, "Cafe")]), None);
        assert_eq!(follow(&Act::Wifi(true), "Wi-Fi", p(0), false, &[(p(0), &Act::Wifi(false), "Wi-Fi")]), Some(p(0)));
        // Nobody can look into a change of the settings, so its name has to do.
        let set = Act::Set(Change::new(|_| ()));
        let switches = [(p(0), &set, "Sound"), (p(1), &set, "Dark")];
        assert_eq!(follow(&set, "Dark", p(0), false, &switches), Some(p(1)));
    }
    #[test]
    fn win_b_skips_controls_and_hidden_icons() {
        let controls = [(Place::Chrome(0), &Act::Wifi(true))];
        assert_eq!(first_tray(controls.into_iter()), None);
        let icons = [(Place::Chrome(1), &Act::Tray(3)), (Place::Chrome(2), &Act::Tray(6))];
        assert_eq!(first_tray(controls.into_iter().chain(icons)), Some(Place::Chrome(1)));
    }

    #[test]
    fn a_key_opens_its_panel_where_the_pointer_is() {
        let (start, home, clips) = (What::Start, What::Home, What::Clips);
        assert_eq!(answer(None, &start, 1, true), Answer::Open);
        assert_eq!(answer(Some((&start, 1)), &start, 1, true), Answer::Close);
        assert_eq!(answer(Some((&start, 1)), &start, 2, true), Answer::Move);
        // The Windows key closes whatever is open, but only on its own screen.
        assert_eq!(answer(Some((&home, 1)), &start, 1, true), Answer::Close);
        assert_eq!(answer(Some((&home, 1)), &start, 2, true), Answer::Move);
        assert_eq!(answer(Some((&start, 1)), &clips, 1, false), Answer::Open);
        assert_eq!(answer(Some((&clips, 1)), &clips, 2, false), Answer::Move);
    }

    #[test]
    fn switcher_ignores_still_cursor_until_it_moves() {
        let mut origin = Some((500, 300));
        assert!(!pointer_moved(&mut origin, (500, 300)));
        assert!(!pointer_moved(&mut origin, (504, 297)));
        assert_eq!(origin, Some((500, 300)));
        assert!(pointer_moved(&mut origin, (505, 300)));
        assert_eq!(origin, None);
        assert!(pointer_moved(&mut origin, (500, 300)));
    }
}
