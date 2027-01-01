//! Right-click menus.
use crate::kept::Kind as Kept;
use crate::search;
use crate::state::*;
use crate::ui::*;
use crate::win::Role;
use smooth_compose::painter::Shared;
use smooth_core::clean::How;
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
        Deed::NoRecall => ask(tr("Delete all snapshots of Recall?"), g::DELETE, tr("Delete")),
        Deed::Remove(e) => (tr("Remove {} and its data?").replace("{}", super::debloat::app(e).0), g::DELETE, tr("Remove")),
        // These do not ask.
        Deed::NotesOut | Deed::NotesIn | Deed::NoteSound(_) | Deed::NotePicture(_) => (String::new(), g::NOTE, ""),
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
            if !game && partners(st, id).next().is_some() {
                v.push(i(g::SNAP, tr("Side by side with…"), Act::Open(What::Menu(Menu::Partner(id.clone())))));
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
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Open(What::Folder(key.clone())))];
            if let Some(f) = st.cfg.bar.folder(key).filter(|f| f.apps.len() == 2) {
                if f.is_pair() {
                    // Its button opens both, so each of them is to be had here.
                    v = vec![i(g::SNAP, tr("Open side by side"), Act::Pair(key.clone()))];
                    v.extend(f.apps.iter().map(|a| i(NONE, &st.app_name(a), Act::App(a.clone()))));
                }
                let (this, on) = (key.clone(), !f.pair);
                let act = Change::new(move |c: &mut smooth_core::config::Config| c.bar.folders.iter_mut().filter(|f| f.key() == this).for_each(|f| f.pair = on));
                v.push(None);
                v.push(i(if f.pair { g::CHECK } else { NONE }, tr("One click opens both side by side"), Act::Set(act)));
            }
            v.extend([None, i(g::APPS, tr("Take all apps out"), Act::Set(act))]);
            v
        }
        Menu::Partner(id) => {
            let one = |other: &String| {
                let (a, b) = (id.clone(), other.clone());
                i(NONE, &st.app_name(other), Act::Set(Change::new(move |c: &mut smooth_core::config::Config| c.bar.pair(&a, &b))))
            };
            partners(st, id).take(16).map(one).collect()
        }
        Menu::Button(id) => {
            let Some(b) = st.cfg.bar.buttons.iter().find(|b| b.id == *id) else { return vec![] };
            let (id, at, n) = (*id, st.cfg.bar.buttons.iter().position(|b| b.id == *id).unwrap_or(0), st.cfg.bar.buttons.len());
            let go = |by: isize| Act::Set(Change::new(move |c: &mut smooth_core::config::Config| c.bar.move_button(id, by)));
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Button(id))];
            if b.does == smooth_core::buttons::Does::Path {
                v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(b.target.clone())));
            }
            v.push(None);
            if at > 0 {
                v.push(i(g::BACK, tr("One place earlier"), go(-1)));
            }
            if at + 1 < n {
                v.push(i(g::AHEAD, tr("One place later"), go(1)));
            }
            v.extend([
                i(g::EDIT, tr("Edit"), Act::Open(What::Settings(Page::Apps))),
                i(g::ADD, tr("New button"), Act::Button(0)),
                None,
                bad(g::DELETE, tr("Remove"), Act::Set(Change::new(move |c: &mut smooth_core::config::Config| c.bar.remove_button(id)))),
            ]);
            v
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
            vec![i(g::WINDOW, tr("Open"), Act::OpenFile(path.clone(), false)), i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy the path"), Act::Copy(path.clone()))]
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
                i(if st.cfg.stickies.show { g::CHECK } else { g::NOTE }, tr("Sticky notes"), super::settings::show_stickies(st)),
            ]);
            if let Some(b) = &st.battery {
                v.push(i(if st.cfg.battery.show { g::CHECK } else { super::bar::battery_glyph(b) }, tr("Floating battery"), super::settings::show_battery(st)));
            }
            v.extend([
                None,
                i(g::INFO, tr("Show me around"), Act::Open(What::Welcome(0))),
                i(g::SPEED, tr("Task Manager"), Act::Url(crate::search::task_manager())),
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
                Role::Board => (settings(Page::Floating), tr("Hide the clipboard"), super::settings::show_board(st)),
                Role::Notes => (i(g::ADD, tr("New note"), Act::StickyAdd), tr("Hide the notes"), super::settings::show_stickies(st)),
                Role::Battery => (settings(Page::Floating), tr("Hide the battery"), super::settings::show_battery(st)),
                Role::Slip(id) => (i(g::NOTE, tr("All notes"), Act::StickyGo(0)), tr("Back among the others"), Act::StickyOut(*id, false)),
                _ => (i(g::WINDOW, crate::desk::TITLE, Act::Open(What::Manager(Pane::Overview))), tr("Hide the widget"), Act::Deed(Deed::Widget(false))),
            };
            let mut v = vec![first];
            if !st.desk.folded {
                v.push(i(g::RESTART, tr("Original size"), Act::Unstretch));
            }
            if *role == Role::Notes && !st.desk.folded {
                v.extend([None, i(g::SAVE, tr("Save all notes as a file"), Act::Deed(Deed::NotesOut)), i(g::FOLDER, tr("Bring in notes from a file"), Act::Deed(Deed::NotesIn))]);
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
        Menu::Letters => {
            let now = super::snippet::family(&st.look_of_snippet().family);
            let line = |f: &str| i(if now.eq_ignore_ascii_case(f) { g::CHECK } else { NONE }, f, Act::Dress(smooth_core::rich::Change::Family(f.into())));
            let other = Some(now.as_str()).filter(|n| !n.is_empty() && !super::snippet::FACES.iter().any(|f| f.eq_ignore_ascii_case(n)));
            other.into_iter().chain(super::snippet::FACES).map(line).collect()
        }
        Menu::Call(key) => {
            let Some(call) = st.calls.iter().chain(&st.rings).find(|c| c.key == *key) else { return vec![] };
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
        Menu::Program(exe) => {
            let mut v = vec![];
            if st.app_of(exe).is_some() {
                v.push(i(g::WINDOW, tr("Bring to the front"), Act::Program(exe.clone())));
            }
            v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(exe.clone())));
            // Explorer is also the desktop, and Smooth has a way of its own to end.
            let own = std::env::current_exe().is_ok_and(|e| e.to_string_lossy().eq_ignore_ascii_case(exe));
            if !own && !of_windows(exe) {
                v.extend([None, bad(g::STOP, tr("End task"), Act::EndProgram(exe.clone()))]);
            }
            v
        }
        Menu::Clean(id) => {
            let Some(x) = st.stash.get(*id) else { return vec![] };
            let name = |h| match h {
                How::Plain => (g::PASTE, tr("Plain text")),
                How::Upper => (g::TEXT, tr("CAPITAL LETTERS")),
                How::Lower => (g::TEXT, tr("small letters")),
                How::Sentence => (g::TEXT, tr("Like a sentence")),
                How::Title => (g::TEXT, tr("Every Word Large")),
                How::OneLine => (g::LIST, tr("Without line breaks")),
                How::Tidy => (g::LIST, tr("Without extra spaces")),
            };
            let of = |h: How| h.from(&x.kind).is_some().then(|| i(name(h).0, name(h).1, Act::PasteAs(*id, h)));
            How::ALL.into_iter().filter_map(of).collect()
        }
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
            ];
            if x.snippet() {
                v.pop();
                v.push(i(g::EDIT, tr("Edit"), Act::Open(What::Snippet(*id))));
            } else if matches!(x.kind, StashKind::Text(_)) {
                v.push(i(g::EDIT, tr("Save as a snippet…"), Act::Open(What::Snippet(*id))));
            }
            v.push(None);
            if How::Plain.from(&x.kind).is_some() {
                v.insert(1, i(g::BRUSH, tr("Paste as…"), Act::Open(What::Menu(Menu::Clean(*id)))));
            }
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

/// The other apps on the bar.
fn partners<'a>(st: &'a State, id: &'a str) -> impl Iterator<Item = &'a String> {
    st.tasks.iter().map(|t| &t.id).filter(move |t| *t != id && !smooth_core::config::Folder::is(t) && !t.starts_with("steam:"))
}

/// Without these there is no desktop, or something of Windows stops that nobody would connect with them. Many of them run at once.
pub fn of_windows(exe: &str) -> bool {
    const NAMES: [&str; 22] = [
        "explorer",
        "svchost",
        "sihost",
        "dwm",
        "csrss",
        "winlogon",
        "wininit",
        "lsass",
        "services",
        "smss",
        "ctfmon",
        "runtimebroker",
        "taskhostw",
        "fontdrvhost",
        "conhost",
        "dllhost",
        "shellhost",
        "shellexperiencehost",
        "startmenuexperiencehost",
        "searchhost",
        "textinputhost",
        "applicationframehost",
    ];
    let exe = exe.to_lowercase();
    let name = exe.rsplit('\\').next().unwrap_or("");
    exe.contains(r":\windows\") && name.strip_suffix(".exe").is_some_and(|n| NAMES.contains(&n))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_belongs_to_windows_is_not_ended() {
        for (exe, is) in [
            (r"C:\Windows\System32\svchost.exe", true),
            (r"C:\Windows\explorer.exe", true),
            (r"c:\windows\system32\SIHOST.EXE", true),
            (r"C:\Windows\SystemApps\Microsoft.Windows.Search_cw5n1h2txyewy\SearchHost.exe", true),
            (r"C:\Windows\System32\notepad.exe", false),
            (r"C:\Games\svchost.exe", false),
            (r"C:\Program Files\App\app.exe", false),
        ] {
            assert_eq!(of_windows(exe), is, "{exe}");
            let st = crate::render::demo(true, None, None);
            let ends = items(&st, 0, &Menu::Program(exe.into())).iter().flatten().any(|i| matches!(i.act, Act::EndProgram(_)));
            assert_eq!(ends, !is, "{exe}");
        }
    }
    use crate::render::{demo, english, stage_snippets};
    fn acts(st: &State, m: Menu) -> Vec<Act> {
        items(st, 1, &m).into_iter().flatten().map(|i| i.act).collect()
    }
    #[test]
    fn a_program_in_a_list_can_be_ended_unless_it_is_the_desktop() {
        let _english = english();
        let mut st = demo(true, None, None);
        let exe = r"D:\Tools\Paint.exe".to_string();
        let end = Act::EndProgram(exe.clone());
        assert_eq!(acts(&st, Menu::Program(exe.clone())), [Act::Reveal(exe.clone()), end.clone()], "it has no window to bring forward");
        let w = smooth_platform::wins::Win { hwnd: 991, title: "x".into(), aumid: String::new(), exe: exe.to_uppercase(), pid: 1, minimized: false, monitor: 1 };
        st.wins.push(w);
        st.owner.insert(991, "paint".into());
        assert_eq!(acts(&st, Menu::Program(exe.clone()))[0], Act::Program(exe));
        for exe in [r"C:\Windows\explorer.exe".to_string(), std::env::current_exe().unwrap().to_string_lossy().into_owned()] {
            assert_eq!(acts(&st, Menu::Program(exe.clone())), [Act::Reveal(exe)]);
        }
    }
    #[test]
    fn two_apps_become_one_button_that_opens_both() {
        let _english = english();
        let mut st = demo(true, None, None);
        let id = st.tasks[0].id.clone();
        let menu = items(&st, 1, &Menu::Partner(id.clone()));
        assert!(menu.len() > 1 && acts(&st, Menu::App(id.clone())).contains(&Act::Open(What::Menu(Menu::Partner(id.clone())))));
        let Some(Act::Set(c)) = menu[0].as_ref().map(|i| i.act.clone()) else { panic!() };
        c.0(&mut st.cfg);
        let f = st.cfg.bar.folder_of(&id).unwrap().clone();
        assert!(f.is_pair() && f.apps[0] == id);
        let all = acts(&st, Menu::Folder(f.key()));
        assert_eq!(all[..3], [Act::Pair(f.key()), Act::App(f.apps[0].clone()), Act::App(f.apps[1].clone())]);
        assert!(st.app_name(&f.key()).contains(" + "));
        st.cfg.bar.join("third", &f.key());
        assert!(!st.cfg.bar.folder(&f.key()).unwrap().is_pair(), "with three of them it is a folder");
    }
    #[test]
    fn a_text_can_be_written_differently_and_become_a_snippet() {
        let _english = english();
        let mut st = demo(true, None, None);
        let own = stage_snippets(&mut st);
        for (kind, ways, new) in [(StashKind::Text("a".into()), 7, true), (StashKind::Files(vec!["a".into()]), 1, false), (StashKind::Image("a".into()), 0, false)] {
            st.stash.push(kind, 1, None);
            let id = st.stash.items[0].id;
            assert_eq!(acts(&st, Menu::Clean(id)).len(), ways);
            let all = acts(&st, Menu::Stash(id));
            assert_eq!((all.contains(&Act::Open(What::Menu(Menu::Clean(id)))), all.contains(&Act::Open(What::Snippet(id)))), (ways > 0, new));
        }
        let all = acts(&st, Menu::Stash(own));
        assert!(all.contains(&Act::Open(What::Snippet(own))) && !all.contains(&Act::StashPin(own)), "it is kept anyway");
    }
}
