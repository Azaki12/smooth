//! Right-click menus.
use crate::kept::Kind as Kept;
use crate::search;
use crate::state::*;
use crate::ui::*;
use crate::win::Role;
use smooth_compose::painter::Shared;
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_core::removal::{self, Remove};
use smooth_core::stash::StashKind;
use smooth_platform::desktops::Do;

struct Item {
    glyph: char,
    label: String,
    act: Act,
    bad: bool,
}
const ROW: f32 = 34.0;
const GAP: f32 = 9.0;
/// Marks a line that only says something.
const QUESTION: char = ' ';
/// Leaves the place of the icon empty.
const NONE: char = '\0';

/// Names what the uninstaller belongs to, which may be more than the app that was clicked.
pub fn question(st: &State, id: &str) -> String {
    let name = match st.app(id).map(|a| &a.remove) {
        Some(Remove::Entry(e)) => removal::title(&st.app_name(id), e),
        _ => st.app_name(id),
    };
    tr("Uninstall {}?").replace("{}", &name)
}
/// The question before something that cannot be undone, and what the button for it says.
pub fn sure(st: &State, d: Deed) -> (String, char, &'static str) {
    let ask = |q: &str, gl, b| (q.to_string(), gl, b);
    match d {
        Deed::Restore => ask(tr("Replace all settings?"), g::FOLDER, tr("Choose a file")),
        Deed::Reset => ask(tr("Reset all settings?"), g::REFRESH, tr("Reset")),
        Deed::Clear(Kept::Clips) => ask(tr("Clear the clipboard list?"), g::DELETE, tr("Clear all")),
        Deed::Clear(Kept::Lists) => ask(tr("Clear to-dos and events?"), g::DELETE, tr("Clear all")),
        Deed::Clear(Kept::Screen) => ask(tr("Clear the screen time?"), g::DELETE, tr("Clear all")),
        Deed::Clear(Kept::All) => ask(tr("Clear settings and all lists?"), g::DELETE, tr("Clear everything")),
        _ => (tr("Go back to {}?").replace("{}", &st.desk.before.map_or(String::new(), |v| v.to_string())), g::BACK, tr("Go back")),
    }
}
fn items(st: &State, monitor: isize, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: true });
    match m {
        Menu::App(id) => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let windows = st.windows_on(id, monitor).len();
            let open = windows > 0;
            let game = id.starts_with("steam:");
            let mut v = vec![];
            if open && !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            }
            v.extend(search::private(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            if windows > 1 {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            v.push(None);
            v.push(if t.is_some_and(|t| t.pinned) { i(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.clone())) } else { i(g::PIN, tr("Pin to the bar"), Act::Pin(id.clone())) });
            v.push(if st.cfg.bar.icons.contains_key(id) { i(g::RESTART, tr("Original icon"), Act::ResetIcon(id.clone())) } else { i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.clone())) });
            if st.cfg.bar.folder_of(id).is_some() {
                let out = id.clone();
                let act = Change::new(move |c: &mut smooth_core::config::Config| {
                    c.bar.take_out(&out);
                    c.bar.tidy_folders();
                });
                v.push(i(g::BACK, tr("Take out of the folder"), Act::Set(act)));
            }
            v.push(i(g::HIDE, tr("Hide from the bar"), Act::HideApp(id.clone())));
            if open {
                v.push(None);
                v.push(i(g::CLOSE, if windows > 1 { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.clone())));
                // Explorer is also the desktop.
                if !id.eq_ignore_ascii_case(smooth_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("End task"), Act::EndTask(id.clone())));
                }
            }
            v
        }
        Menu::Folder(key) => {
            let gone = key.clone();
            let act = Change::new(move |c: &mut smooth_core::config::Config| c.bar.folders.retain(|f| f.key() != gone));
            vec![i(g::WINDOW, tr("Open"), Act::Open(What::Folder(key.clone()))), None, i(g::APPS, tr("Take all apps out"), Act::Set(act))]
        }
        Menu::Profiles => {
            let p = &st.cfg.profiles;
            let mut v: Vec<_> = p.list.iter().map(|x| i(if p.now == Some(x.id) { g::CHECK } else { NONE }, &st.profile_name(x.id), super::settings::use_profile(x.id))).collect();
            if !v.is_empty() {
                v.push(None);
            }
            v.extend([i(g::ADD, tr("New profile"), super::settings::new_profile(st)), i(g::SETTINGS, tr("Edit"), Act::Open(What::Settings(Page::Spaces)))]);
            v
        }
        Menu::Layouts => {
            let mut v: Vec<_> = st.cfg.windows.layouts.iter().map(|l| i(g::WINDOW, &l.name, Act::BringLayout(l.id))).collect();
            if !v.is_empty() {
                v.push(None);
            }
            v.extend([i(g::ADD, tr("Save the open windows"), Act::SaveLayout(None)), i(g::SETTINGS, tr("Edit"), Act::Open(What::Settings(Page::Spaces)))]);
            v
        }
        Menu::ProfileApp(id) => {
            let id = *id;
            let now = st.cfg.profiles.get(id).map_or("", |p| &p.app);
            // What is open and what is pinned; everything else can be opened first.
            let mut apps: Vec<&String> = st.tasks.iter().map(|t| &t.id).filter(|t| !smooth_core::config::Folder::is(t)).take(16).collect();
            if !now.is_empty() && !apps.iter().any(|a| *a == now) {
                apps.insert(0, &st.cfg.profiles.get(id).unwrap().app);
            }
            let line = |a: &String| {
                let app = a.clone();
                let act = Act::Set(Change::new(move |c: &mut smooth_core::config::Config| c.profiles.get_mut(id).into_iter().for_each(|p| p.app.clone_from(&app))));
                i(if a == now { g::CHECK } else { NONE }, &st.app_name(a), act)
            };
            apps.into_iter().map(line).collect()
        }
        Menu::Desktops => {
            let d = &st.desktops;
            let mut v: Vec<_> = (0..d.names.len()).map(|n| i(if n == d.now { g::CHECK } else { NONE }, &super::bar::desktop_name(st, n), Act::Desktop(Do::Go(n)))).collect();
            v.extend([None, i(g::ADD, tr("New desktop"), Act::Desktop(Do::New)), i(g::GRID, tr("Show all desktops"), Act::Desktop(Do::All))]);
            if d.names.len() > 1 {
                v.push(i(g::CLOSE, tr("Close this desktop"), Act::Desktop(Do::Close)));
            }
            v.extend([None, i(g::EDIT, tr("Customize the bar"), Act::Open(What::Customize))]);
            v
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), act: Act::None, bad: false };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::Sure(d) => {
            let (label, glyph, yes) = sure(st, *d);
            vec![Some(Item { glyph: QUESTION, label, act: Act::None, bad: false }), None, bad(glyph, yes, Act::Deed(*d)), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::File(path) => {
            vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy the path"), Act::Copy(path.clone()))]
        }
        Menu::Bar => {
            let mut v = vec![];
            if st.update.newer().is_some() {
                v = vec![i(g::DOWNLOAD, tr("Update Smooth"), Act::Open(What::Update)), None];
            }
            v.extend([
                i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
                i(g::EDIT, tr("Customize the bar"), Act::Open(What::Customize)),
                None,
                i(g::SCREEN, tr("Profiles"), Act::Open(What::Menu(Menu::Profiles))),
                i(g::STASH, tr("Window layouts"), Act::Open(What::Menu(Menu::Layouts))),
                None,
                i(g::WINDOW, crate::desk::TITLE, Act::Open(What::Manager(Pane::Overview))),
                i(g::GRID, tr("Small widget"), Act::Deed(Deed::Widget(true))),
                i(if st.cfg.clock.show { g::CHECK } else { g::CLOCK }, tr("Floating clock"), super::settings::show_clock(st)),
                i(if st.cfg.board.show { g::CHECK } else { g::PASTE }, tr("Floating clipboard"), super::settings::show_board(st)),
                None,
                i(g::SPEED, tr("Task Manager"), Act::Url("taskmgr.exe".into())),
                i(g::RESTART, tr("Restart Explorer"), Act::RestartExplorer),
                None,
                i(g::CLOSE, tr("Quit"), Act::Quit),
            ]);
            v
        }
        Menu::Floating(role) => {
            let settings = |p| i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(p)));
            let (first, hide, away) = match role {
                Role::Clock => (settings(Page::Clock), tr("Hide the clock"), super::settings::show_clock(st)),
                Role::Board => (settings(Page::Privacy), tr("Hide the clipboard"), super::settings::show_board(st)),
                _ => (i(g::WINDOW, crate::desk::TITLE, Act::Open(What::Manager(Pane::Overview))), tr("Hide the widget"), Act::Deed(Deed::Widget(false))),
            };
            let mut v = vec![first];
            if !st.desk.folded {
                v.push(i(g::RESTART, tr("Original size"), Act::Unstretch));
            }
            v.extend([None, i(g::CLOSE, hide, away)]);
            v
        }
        Menu::Language => {
            let now = st.cfg.general.language.as_str();
            let line = |code: &str, label: &str| {
                let chosen = code.to_string();
                let act = Act::Set(Change::new(move |c: &mut smooth_core::config::Config| c.general.language = chosen.clone()));
                i(if now == code { g::CHECK } else { NONE }, label, act)
            };
            let mut v = vec![line(smooth_core::i18n::AUTO, tr("Auto"))];
            v.extend(smooth_core::i18n::locales().iter().map(|l| line(l.code, l.name())));
            v
        }
        Menu::Call(key) => {
            let Some(call) = st.calls.iter().find(|c| c.key == *key) else { return vec![] };
            call.choices.iter().enumerate().map(|(n, l)| i(if n == call.chosen { g::CHECK } else { NONE }, l, Act::CallChoose(key.clone(), n))).collect()
        }
        Menu::Power => vec![
            i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
            i(g::MOON, tr("Sleep"), Act::Session(Session::Sleep)),
            i(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
            None,
            i(g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
            i(g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
        ],
        Menu::Tray(pid, key) => {
            let (glyph, label) = if st.cfg.bar.tray_pins.contains(key) { (g::UNPIN, tr("Unpin from the bar")) } else { (g::PIN, tr("Pin to the bar")) };
            let mut rows = vec![i(glyph, label, super::quick::toggle_pin(key.clone()))];
            if let Some(pid) = pid {
                rows.push(bad(g::STOP, tr("End task"), Act::EndProcess(*pid)));
            }
            rows
        }
        Menu::Stash(id) => {
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return vec![] };
            let mut v = vec![
                i(g::PASTE, tr("Paste"), Act::Paste(*id)),
                i(g::COPY, tr("Copy"), Act::StashCopy(*id)),
                i(if x.pinned { g::UNPIN } else { g::PIN }, if x.pinned { tr("Unpin") } else { tr("Keep") }, Act::StashPin(*id)),
                None,
            ];
            match &x.kind {
                StashKind::Files(f) => {
                    if let Some(f) = f.first() {
                        v.push(i(g::WINDOW, tr("Open"), Act::Url(f.clone())));
                        v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into())))),
                StashKind::Image(p) => {
                    v.push(i(g::TEXT, tr("Choose text in it"), Act::Words(p.clone())));
                    v.push(i(g::COPY, tr("Copy all the text in it"), Act::AllWords(p.clone())));
                    v.extend([i(g::WINDOW, tr("Open"), Act::Url(p.clone())), i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), i(g::FOLDER, tr("Save to Pictures"), Act::SavePicture(*id))])
                }
                _ => {}
            }
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(bad(g::DELETE, tr("Delete"), Act::StashDelete(*id)));
            v
        }
    }
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    let v = items(st, ctx.monitor, m);
    let w = v.iter().flatten().map(|i| sh.measure(&i.label, 13.0, if i.glyph == QUESTION { 600 } else { 400 }, None).0 - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let w = w.fold(120.0, f32::max).min(320.0);
    (w.ceil() + 68.0, v.iter().map(|i| if i.is_some() { ROW } else { GAP }).sum::<f32>() + 14.0)
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    let c = ui.c;
    let mut a = ui.p.area().inset(7.0, 7.0);
    for i in items(ui.st, ui.ctx.monitor, m) {
        let Some(i) = i else {
            let r = a.cut_top(GAP);
            ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            continue;
        };
        let r = a.cut_top(ROW);
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            continue;
        }
        ui.spot(r, &i.label, 11.0, i.act);
        let mut q = r.inset(11.0, 0.0);
        let col = if i.bad { c.bad } else { c.text };
        let place = q.cut_left(16.0);
        if i.glyph != NONE {
            ui.p.icon(i.glyph, place, 14.0, if i.bad { c.bad } else { c.dim });
        }
        q.cut_left(12.0);
        ui.text(&i.label, q, 13.0, 400, col);
    }
}
