//! Draws any view into a file, without touching the screen: `smooth --render home out.png`.
//! Used to look at the interface while working on it, and for the pictures in the docs.
use crate::state::*;
use crate::ui::*;
use crate::{layout, views};
use smooth_compose::{Bitmap, Gfx, Painter};
use smooth_core::agents::{Agent, Phase};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::config::{Agents, Ahead, Clock, Config, Corners, Day, Edge, Face, Folder, Ground, Island, Share, Stand, Weight};
use smooth_core::date::Date;
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Sky, Town, Weather};
use smooth_core::i18n::tr;
use smooth_core::ics::Event;
use smooth_core::release::{Note, Release, Version};
use smooth_core::removal::{Entry, Remove};
use smooth_core::stash::{Picture, Sort, StashKind};
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::tasks::Task;
use smooth_core::usage::{Plan, Window};
use smooth_core::{rect, Rect};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::System::WinRT::*;

/// `what out.png [light] [en|pl|ru|…] [scale=1.5] [wall=picture.jpg] [accent=#rrggbb] [edge=bottom|top|left|right] [screen]`
/// `screen`: a whole one, with the bar and the view in the middle.
/// With an accent the picture is used as it is, so that several views can be put back into one scene.
pub fn run(args: &[String]) -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        let has = |f: &str| args.iter().any(|a| a == f);
        let val = |f: &str| args.iter().find_map(|a| a.strip_prefix(f)?.strip_prefix('='));
        smooth_core::i18n::set_language(args.iter().find(|a| smooth_core::i18n::find(a).is_some()).map_or("en", |a| a.as_str()));
        let gfx = Gfx::new()?;
        gfx.shared.set_locale(smooth_core::i18n::tag());
        let scale: f32 = val("scale").and_then(|s| s.parse().ok()).unwrap_or(1.0);
        let mut st = demo(!has("light"), val("wall"), val("accent").and_then(Color::parse));
        if let Some(e) = val("edge") {
            st.cfg.bar.edge = Edge::ALL.iter().copied().find(|x| format!("{x:?}").eq_ignore_ascii_case(e)).unwrap_or(Edge::Bottom);
        }
        let name = args.first().map_or("bar", |s| s.as_str());
        if name == "layers" {
            let dir = std::path::PathBuf::from(args.get(1).map_or(".", |s| s.as_str()));
            let names: Vec<_> = args[2.min(args.len())..].iter().filter(|a| *a != "light" && smooth_core::i18n::find(a).is_none() && !a.contains('=')).collect();
            // Sharp enough to be seen from up close.
            crate::icons::SIZE.store(256, std::sync::atomic::Ordering::Relaxed);
            let picture = |f: &str| val(f).and_then(|p| os::image::load(p, 512).ok()).map(|p| Bitmap::new(p.w, p.h, p.bgra));
            let mut icons = std::collections::HashMap::from([("Notes".to_string(), picture("icon"))]);
            icons.insert(format!("{}{}", crate::icons::FACE, val("face").unwrap_or("")), picture("face"));
            let staged = || {
                let mut st = demo(!has("light"), None, val("accent").and_then(Color::parse));
                st.notes[0].face = val("face").map(|f| smooth_core::toast::Face { path: f.into(), round: true });
                if let Some(p) = val("cover").and_then(|p| os::image::load(p, 640).ok()) {
                    let tint = smooth_core::color::accent(&p.rgba());
                    st.cover = Some((Arc::new(p.clone()), Bitmap::new(p.w, p.h, p.bgra), tint));
                }
                st
            };
            return layers(&gfx, staged, icons, &dir, &names, scale);
        }
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            std::process::exit(2);
        };
        if list.first() == Some(&What::Gadget) {
            (st.desk.tall, st.desk.notice_tall) = views::gadget::measure(&gfx, &st);
        }
        if list.first() == Some(&What::Words) {
            st.reader = Some(stage_reader(&gfx)?);
        }
        if list.first() == Some(&What::Board) {
            st.desk.notice_tall = views::board::measure(&gfx, &st);
        }
        let out = args.get(1).cloned().unwrap_or("out.png".into());
        // The first pass finds out which pictures are needed.
        for _ in 0..2 {
            gfx.shared.cut();
            let (w, h, px) = paint(&gfx, &st, &list, scale, has("screen"))?;
            let wanted: Vec<String> = st.wanted.borrow_mut().drain().collect();
            for k in wanted {
                // The pictures on made-up notes come with Windows, and nothing of the user's is looked at.
                let own = k.strip_prefix(crate::icons::NOTE);
                let i = own.map_or_else(|| crate::icons::load(&k, None), |p| os::image::load(p, 640).ok()).map(|p| Bitmap::new(p.w, p.h, p.bgra));
                st.icons.borrow_mut().insert(k, i);
            }
            os::image::save_png(std::path::Path::new(&out), &Pixels { w, h, bgra: px })?;
        }
        for s in gfx.shared.cut() {
            eprintln!("does not fit: {s}");
        }
        Ok(())
    }
}

/// All tests of the program speak one language at a time. Most need English, some go through all of them.
#[cfg(test)]
static TONGUE: std::sync::RwLock<()> = std::sync::RwLock::new(());
#[cfg(test)]
pub fn english() -> impl Sized {
    let held = TONGUE.read().unwrap_or_else(|e| e.into_inner());
    smooth_core::i18n::set_language("en");
    held
}
/// Somewhere to draw for the tests, which have a thread each. It has to outlive what is drawn.
#[cfg(test)]
pub fn studio() -> (Rc<Gfx>, impl Sized) {
    let held = english();
    let (gfx, queue) = desk();
    (gfx, (queue, held))
}
/// The same for a test that changes the language.
#[cfg(test)]
pub fn studio_abroad() -> (Rc<Gfx>, impl Sized) {
    let held = TONGUE.write().unwrap_or_else(|e| e.into_inner());
    let (gfx, queue) = desk();
    (gfx, (queue, held))
}
/// The program has a thread that keeps COM from its beginning to its end. Tests come and go, and whenever the last of them that
/// uses COM ends, COM takes everything down and unloads the compositor, while the next one, or a thread of the compositor, is at
/// work in it. Called before a test first uses COM.
#[cfg(test)]
pub fn stay() {
    use windows::core::w;
    use windows::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    static STAY: std::sync::Once = std::sync::Once::new();
    STAY.call_once(|| unsafe {
        let _ = windows::Win32::System::Com::CoIncrementMTAUsage().unwrap();
        let _ = LoadLibraryExW(w!("dcomp.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).unwrap();
    });
}
#[cfg(test)]
fn desk() -> (Rc<Gfx>, windows::System::DispatcherQueueController) {
    unsafe {
        stay();
        let _ = RoInitialize(RO_INIT_SINGLETHREADED);
        let queue =
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap();
        (Gfx::new().unwrap(), queue)
    }
}

fn pick(st: &mut State, name: &str) -> Option<Vec<What>> {
    let page = |s: &str| Page::ALL.into_iter().find(|p| format!("{p:?}").to_lowercase() == s);
    let island = |s: &str| Island::ALL.iter().copied().find(|i| format!("{i:?}").to_lowercase() == s);
    Some(vec![match name {
        "bar" => return Some(vec![]),
        "home" => What::Home,
        "home-typing" => {
            (st.tab, st.field) = (Tab::Todo, Some(Field::Agenda));
            for (f, t) in [(Field::Todo, "Send the report in 3 days"), (Field::Agenda, "Dentist next friday quarter past 3")] {
                st.drafts.insert(f, TextBox::new(t));
            }
            What::Home
        }
        "month" => {
            st.month = true;
            st.tab = Tab::Todo;
            What::Home
        }
        "notes" => {
            st.tab = Tab::Notes;
            What::Home
        }
        "start" => What::Start,
        "search" => {
            st.drafts.insert(Field::Search, TextBox::new("no"));
            st.field = Some(Field::Search);
            st.results = crate::search::results(st, "no");
            What::Start
        }
        "code" => What::Code,
        "update" | "updating" | "updated" | "stuck" => {
            st.update = new_version(name != "updated");
            match name {
                "updating" => st.update.stage = Stage::Fetching(0.46),
                "stuck" => st.update.stage = Stage::Failed(tr("What arrived is not what was published").into()),
                _ => {}
            }
            What::Update
        }
        "clips" | "clips-pictures" | "clips-search" | "clips-empty" | "shot" | "pill-shot" => {
            copy(st);
            if name.ends_with("pictures") {
                st.sort = Sort::Pictures;
            }
            if name.ends_with("search") {
                st.drafts.insert(Field::Clips, TextBox::new("the"));
            }
            if name.ends_with("empty") {
                st.stash = Default::default();
            }
            st.field = Some(Field::Clips);
            st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
            st.selected = st.newest();
            match name {
                "shot" => What::Shot,
                "pill-shot" => {
                    (st.track, st.code) = (None, None);
                    What::Island(Island::Pill)
                }
                _ => What::Clips,
            }
        }
        "gadget" => {
            stage_desk(st);
            What::Gadget
        }
        "clock" => What::Clock,
        "battery" => What::Battery,
        "words" => What::Words,
        "snippet" => {
            copy(st);
            let id = stage_snippets(st);
            let i = st.stash.get(id).unwrap();
            let (name, text) = (i.name.clone(), if let StashKind::Text(t) = &i.kind { t.clone() } else { String::new() });
            st.drafts.insert(Field::SnippetName, Field::SnippetName.with(&name));
            st.drafts.insert(Field::Snippet, Field::Snippet.with(&text));
            st.field = Some(Field::Snippet);
            What::Snippet(id)
        }
        "snippet-styled" | "menu-letters" => {
            copy(st);
            let id = stage_signature(st);
            st.field = Some(Field::Snippet);
            if name == "menu-letters" {
                What::Menu(Menu::Letters)
            } else {
                What::Snippet(id)
            }
        }
        "clips-styled" => {
            copy(st);
            let id = stage_signature(st);
            st.clips = st.stash.items.iter().map(|i| i.id).collect();
            st.selected = st.clips.iter().position(|i| *i == id).unwrap_or(0);
            What::Clips
        }
        "snippets" | "snippets-none" | "board-snippets" | "board-snippets-narrow" => {
            stage_board(st);
            if name == "snippets" || name == "snippets-none" {
                st.desk = Desk::default();
            }
            if name != "snippets-none" {
                stage_snippets(st);
            }
            if name.ends_with("narrow") {
                st.desk.board = Some((344.0, 524.0));
            }
            st.sort = smooth_core::stash::Sort::Snippets;
            st.clips = st.stash.find("", st.sort);
            st.selected = 0;
            if name.starts_with("board") {
                What::Board
            } else {
                What::Clips
            }
        }
        "board" => {
            stage_board(st);
            What::Board
        }
        "stickies" | "stickies-wide" | "stickies-small" | "stickies-look" | "stickies-day" | "stickies-alarm" | "stickies-planned" | "stickies-history" | "stickies-more" | "stickies-tags"
        | "stickies-locked" | "slip" | "slip-picture" => {
            stage_stickies(st);
            let id = st.stickies.all[0].id;
            let view = &mut st.desk.notes;
            view.tool = match name {
                "stickies-look" => Some((id, NoteTool::Look)),
                "stickies-day" => Some((id, NoteTool::Day)),
                "stickies-alarm" => Some((id, NoteTool::Alarm)),
                "stickies-more" => Some((id, NoteTool::More)),
                _ => None,
            };
            view.tab = match name {
                "stickies-planned" => NoteTab::Planned,
                "stickies-history" => NoteTab::History,
                _ => NoteTab::Now,
            };
            if matches!(name, "stickies-look" | "stickies-day" | "stickies-alarm" | "stickies-history" | "stickies-more" | "stickies-tags" | "stickies-locked") {
                st.desk.board = Some((300.0, 520.0));
            }
            st.drafts.insert(Field::StickyTime(id), TextBox::new(&st.clock(9 * 60)));
            match name {
                "stickies-tags" => st.desk.notes.tag = Some("home".into()),
                "stickies-locked" => {
                    st.stickies.lock(id, true);
                    st.drafts.remove(&Field::Sticky(id));
                }
                "slip" | "slip-picture" => {
                    let s = st.stickies.all.iter().find(|s| s.pics.is_empty() != (name == "slip-picture") && s.title().starts_with(['S', 'T']));
                    let id = s.map_or(id, |s| s.id);
                    st.stickies.tear(id, true);
                    st.desk.slip = Some(id);
                }
                _ => {}
            }
            st.desk.folded = name == "stickies-small";
            if name == "stickies-wide" {
                st.desk.board = Some((520.0, 440.0));
            }
            What::Stickies
        }
        // The bar with a search box, and the same space between everything on it.
        "even" => {
            (st.cfg.bar.share, st.cfg.bar.search) = (Share::Even, smooth_core::config::SearchShows::Box);
            st.cfg.bar.show(Island::Search, true);
            return Some(vec![]);
        }
        "bar-buttons" | "settings-buttons" => {
            use smooth_core::buttons::{Button, Does};
            let own = [
                (Does::App, st.apps[3].id.clone(), ""),
                (Does::Link, "https://news.example.com".into(), "News"),
                (Does::Link, "https://mail.example.com".into(), "Mail"),
                (Does::Command, "shutdown /h".into(), "Hibernate"),
            ];
            st.cfg.bar.buttons = own.into_iter().zip(1..).map(|((does, target, name), id)| Button { id, name: name.into(), target, does }).collect();
            st.cfg.bar.show(Island::Buttons, true);
            for b in &st.cfg.bar.buttons {
                st.drafts.insert(Field::ButtonName(b.id), TextBox::new(&b.name));
                st.drafts.insert(Field::ButtonDoes(b.id), TextBox::new(&if b.does == Does::App { st.app_name(&b.target) } else { b.target.clone() }));
            }
            if name == "bar-buttons" {
                return Some(vec![]);
            }
            What::Settings(Page::Apps)
        }
        // Some of them over others.
        "bar-stacked" => {
            let bar = &mut st.cfg.bar;
            for i in [Island::Wallpaper, Island::ShowDesktop] {
                bar.show(i, false);
            }
            for (i, on) in [(Island::Cpu, Island::Memory), (Island::Disk, Island::Ai), (Island::Github, Island::Status)] {
                bar.stack(i, on, 1);
            }
            return Some(vec![]);
        }
        "manager" | "manager-stopped" | "manager-newer" | "manager-notice" | "manager-crash" | "manager-looked" => {
            stage_desk(st);
            match name {
                "manager-stopped" => st.desk.running = false,
                "manager-newer" => st.update = new_version(true),
                "manager-looked" => st.update = new_version(false),
                "manager-notice" => st.desk.notice = Some((tr("That did not work").into(), "settings.toml".into(), Instant::now())),
                "manager-crash" => {
                    st.desk.things.crash = Some((os::util::now() - 90_000, "Smooth 0.6.0\npanicked at crates/shell/src/app.rs:120:9:\nindex out of bounds: the len is 0 but the index is 0".into()))
                }
                _ => {}
            }
            What::Manager(match name {
                "manager-newer" | "manager-looked" => Pane::Updates,
                "manager-crash" => Pane::Fix,
                "manager-notice" => Pane::Backup,
                _ => Pane::Overview,
            })
        }
        "about" => {
            st.update = new_version(true);
            What::Settings(Page::About)
        }
        "newer" => {
            st.update = new_version(true);
            What::Home
        }
        "widget-disks" => {
            let two = st.stats.disks.clone();
            st.stats.disks = (0..12).map(|i| os::stats::Disk { letter: (b'C' + i) as char, ..two[i as usize % 2].clone() }).collect();
            (st.stats.disks[1].free, st.stats.disks[1].total) = (0, 0);
            (st.stats.disks[2].letter, st.stats.disks[2].path) = ('\0', r"C:\Mounted\Photos".into());
            What::Widget(Island::Disk)
        }
        "switcher" => What::Switcher,
        "windows" => What::Windows("Notes".into()),
        "settings-spaces" | "menu-profiles" | "menu-layouts" | "bar-profile" => {
            let c = &mut st.cfg;
            c.profiles.add(&c.bar, tr("Everyday"), tr("Work"));
            c.profiles.add(&c.bar, tr("Everyday"), tr("Gaming"));
            c.profiles.choose(2, &mut c.bar);
            c.profiles.list[1].when = smooth_core::profiles::When::Time;
            c.profiles.list[2].when = smooth_core::profiles::When::App;
            let ids: Vec<String> = st.tasks.iter().map(|t| t.id.clone()).collect();
            c.profiles.list[2].app = ids[2].clone();
            let place = |i: usize| smooth_core::layouts::Place { app: ids[i].clone(), ..Default::default() };
            for (id, name, apps) in [(1, tr("Work"), [0, 4, 5]), (2, tr("At home"), [1, 3, 5])] {
                c.windows.layouts.push(smooth_core::layouts::Layout { id, name: name.into(), places: apps.map(place).into() });
            }
            for p in &st.cfg.profiles.list {
                st.drafts.insert(Field::Profile(p.id), TextBox::new(&p.name));
                st.drafts.insert(Field::Hours(p.id), TextBox::new("9:00 – 17:00"));
            }
            for l in &st.cfg.windows.layouts {
                st.drafts.insert(Field::Layout(l.id), TextBox::new(&l.name));
            }
            st.cfg.bar.order = vec![Island::Profile, Island::Desktops, Island::Pill, Island::Apps, Island::Status];
            st.tasks.truncate(6);
            st.code = None;
            match name {
                "bar-profile" => return Some(vec![]),
                "settings-spaces" => What::Settings(Page::Spaces),
                "menu-profiles" => What::Menu(Menu::Profiles),
                _ => What::Menu(Menu::Layouts),
            }
        }
        "settings-search" | "settings-search-loading" => {
            use smooth_core::files::{Finder, Why};
            st.finder = Some(if name == "settings-search" { Finder::Everything("1.4.1".into()) } else { Finder::Windows(Some(Why::Loading)) });
            What::Settings(Page::Search)
        }
        "settings-startup" => {
            st.startup = Some(stage_startup());
            What::Settings(Page::Startup)
        }
        "settings-debloat" => {
            st.debloat = Some(stage_debloat());
            What::Settings(Page::Debloat)
        }
        "manager-debloat" => {
            stage_desk(st);
            st.debloat = Some(stage_debloat());
            What::Manager(Pane::Set(Page::Debloat))
        }
        "menu-recall" => What::Menu(Menu::Sure(Deed::NoRecall)),
        "menu-remove" => What::Menu(Menu::Sure(Deed::Remove(smooth_core::debloat::Extra::Clipchamp))),
        "manager-startup" => {
            stage_desk(st);
            st.startup = Some(stage_startup());
            What::Manager(Pane::Set(Page::Startup))
        }
        "bar-gpu" => {
            st.cfg.bar.order = vec![Island::Memory, Island::Gpu, Island::Desktops, Island::Pill, Island::Apps, Island::Status];
            st.tasks.truncate(4);
            st.code = None;
            return Some(vec![]);
        }
        "folder" | "bar-folder" | "settings-folders" | "menu-folder" => {
            st.cfg.bar.folders = vec![Folder { id: 1, name: tr("Work").into(), apps: st.apps[1..5].iter().map(|a| a.id.clone()).collect(), pair: false }];
            match name {
                "bar-folder" => {
                    st.onto = Some("MSEdge".into());
                    return Some(vec![]);
                }
                "settings-folders" => What::Settings(Page::Apps),
                "menu-folder" => What::Menu(Menu::Folder("folder:1".into())),
                _ => {
                    st.drafts.insert(Field::Folder, TextBox::new(tr("Work")));
                    What::Folder("folder:1".into())
                }
            }
        }
        "media-preview" | "media-paused" => {
            let id = "MSEdge";
            st.players.push(os::media::Player { key: 1, app: id.into(), playing: name == "media-preview", can_play_pause: true, can_prev: true, can_next: true });
            st.owner.insert(401, id.into());
            st.wins.push(os::wins::Win { hwnd: 401, title: "Northern Lights – The Quiet Hours".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: true, monitor: 1 });
            What::Windows(id.into())
        }
        "carried" => What::Carried(61),
        "snap" => What::Snap(Some((1, 0))),
        "menu-app" => What::Menu(Menu::App(st.tasks[1].id.clone())),
        "quick" => What::Quick(Quick::Main),
        "tray-quick" | "tray-pins" | "tray-bar" => {
            for (id, label) in [
                ("Microsoft.Windows.Explorer", "Explorer"),
                (r"C:\Windows\System32\notepad.exe", "Notepad"),
                (r"C:\Windows\System32\Taskmgr.exe", "Task Manager"),
                ("MSEdge", "Microsoft Edge"),
                (r"C:\Windows\System32\SnippingTool.exe", "Snipping Tool"),
                (r"C:\Windows\System32\mstsc.exe", "Remote Desktop"),
            ] {
                let Some(p) = crate::icons::load(id, None) else { continue };
                let i = st.tray.len();
                st.icons.borrow_mut().insert(format!("tray:{i}"), Some(Bitmap::new(p.w, p.h, p.bgra.clone())));
                let mut icon = os::tray::Icon::default();
                icon.tip = label.into();
                icon.pin_key = id.into();
                icon.image = Some(Arc::new(p));
                st.tray.push(icon);
                if matches!(i, 0 | 2 | 3) {
                    st.cfg.bar.toggle_tray_pin(id);
                }
            }
            match name {
                "tray-bar" => {
                    st.cfg.bar.order.retain(|i| !matches!(i, Island::Wallpaper | Island::Github | Island::Ai));
                    st.tasks.retain(|t| matches!(t.id.as_str(), "Microsoft.Windows.Explorer" | "MSEdge" | "Notes"));
                    st.code = None;
                    return Some(vec![]);
                }
                "tray-quick" => What::Quick(Quick::Main),
                _ => What::Quick(Quick::Tray),
            }
        }
        "wifi" | "wifi-refreshing" => {
            st.net.scanning = name == "wifi-refreshing";
            What::Quick(Quick::Wifi)
        }
        "bluetooth" => What::Quick(Quick::Bluetooth),
        "mixer" | "mixer-empty" => {
            st.mixer = true;
            if name == "mixer-empty" {
                st.sound.sessions.clear();
            }
            What::Quick(Quick::Main)
        }
        "sound" => What::Quick(Quick::Sound),
        "power" => What::Quick(Quick::Power),
        "weather" => What::Weather,
        "menu" => What::Menu(Menu::App("Notes".into())),
        "menu-bar" => What::Menu(Menu::Bar),
        "menu-desktops" => What::Menu(Menu::Desktops),
        "menu-start" => What::Menu(Menu::StartApp("Notes".into())),
        "menu-language" => What::Menu(Menu::Language),
        "menu-notes" => What::Menu(Menu::Floating(crate::win::Role::Notes)),
        "home-notes" => {
            stage_stickies(st);
            let id = st.stickies.all[0].id;
            st.stickies.ring_at(id, Some(st.today().at(17 * 60)));
            What::Home
        }
        "menu-uninstall" => What::Menu(Menu::Uninstall("Notes".into())),
        "tip" => What::Tip("Visual Studio Code".into()),
        "customize" | "customize-bar" => {
            st.arranging = true;
            st.code = None;
            st.notes.clear();
            (st.events, st.own) = (vec![], vec![]);
            if name == "customize-bar" {
                for (i, s) in [(Island::Memory, Stand::Start), (Island::Cpu, Stand::Start), (Island::Status, Stand::End)] {
                    st.cfg.bar.put(i, s, None);
                }
                return Some(vec![]);
            }
            What::Customize
        }
        // Pulled to another length: much longer, and as short as can be.
        "bar-long" | "bar-short" => {
            st.code = None;
            st.arranging = true;
            for i in st.cfg.bar.order.clone().into_iter().chain([Island::Network, Island::Gpu, Island::ScreenTime, Island::Search]) {
                if matches!(i, Island::ShowDesktop) || name == "bar-long" && matches!(i, Island::Network | Island::Gpu | Island::ScreenTime) {
                    continue;
                }
                st.cfg.bar.show(i, true);
                let edge = st.cfg.bar.edge;
                let to = match (name, i) {
                    ("bar-short", Island::Apps) => 220.0,
                    ("bar-short", _) => 1.0,
                    (_, Island::Apps) => 640.0,
                    _ if edge.upright() => 120.0,
                    _ => 200.0,
                };
                st.cfg.bar.stretch(i, Some(to));
            }
            return Some(vec![]);
        }
        "arrange" => {
            st.arranging = true;
            What::Arrange
        }
        "welcome0" => What::Welcome(0),
        "welcome1" => What::Welcome(1),
        "welcome2" => What::Welcome(2),
        "welcome3" => What::Welcome(3),
        "welcome4" => What::Welcome(4),
        "welcome5" => What::Welcome(5),
        _ => match name.split_once('-') {
            Some(("settings", p)) => match p.strip_prefix("find-") {
                Some(find) => {
                    st.drafts.insert(Field::Find, TextBox::new(find));
                    What::Settings(Page::General)
                }
                None => What::Settings(page(p)?),
            },
            // Words that are parts of its settings, in any order.
            Some(("clock", p)) => {
                let c = &mut st.cfg.clock;
                for p in p.split('-') {
                    match p {
                        "analog" => c.face = Face::Analog,
                        "ticks" => c.numbers = false,
                        "seconds" => c.seconds = true,
                        "bare" => c.ground = Ground::Off,
                        "solid" => c.ground = Ground::Solid,
                        "round" => c.corners = Corners::Round,
                        "bold" => c.weight = Weight::Bold,
                        "thin" => c.weight = Weight::Thin,
                        "short" => c.day = Day::Short,
                        "alone" => c.day = Day::Off,
                        "accent" => c.color = "accent".into(),
                        "yellow" => c.back = "#facc15".into(),
                        "twelve" => c.hours = Clock::H12,
                        "georgia" => c.font = "Georgia".into(),
                        "large" => c.size = 2.0,
                        "world" => {
                            c.cities = ["Tokyo", "New York"].iter().filter_map(|n| Some(smooth_core::cities::find(n).into_iter().next()?.0)).collect();
                            c.days = vec![Ahead { name: tr("Holiday").into(), on: Date::of(st.now).add(47) }];
                        }
                        _ => return None,
                    }
                }
                What::Clock
            }
            Some(("board", p)) => {
                stage_board(st);
                match p {
                    "small" => st.desk.folded = true,
                    "pictures" => st.sort = Sort::Pictures,
                    "picture" => st.selected = 5,
                    "narrow" => st.desk.board = Some((344.0, 524.0)),
                    "narrow-pictures" => (st.desk.board, st.sort) = (Some((344.0, 524.0)), Sort::Pictures),
                    "choosing" => (st.desk.choosing, st.selected) = (Some(true), 2),
                    "empty" => st.stash = Default::default(),
                    "off" => (st.stash, st.cfg.feeds.clipboard) = (Default::default(), false),
                    "notice" => st.desk.notice = Some((tr("Copied").into(), String::new(), Instant::now())),
                    find => drop(st.drafts.insert(Field::Clips, TextBox::new(find))),
                }
                st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
                What::Board
            }
            Some(("battery", p)) => {
                let (percent, plugged, minutes) = match p {
                    "low" => (9, false, Some(24)),
                    "warn" => (18, false, Some(52)),
                    "charging" => (64, true, None),
                    _ => return None,
                };
                st.battery = Some(os::power::Battery { percent, charging: plugged, plugged, saver: false, minutes });
                What::Battery
            }
            Some(("gadget", p)) => {
                stage_desk(st);
                match p {
                    "small" => st.desk.folded = true,
                    "stopped" => st.desk.running = false,
                    "notice" => st.desk.notice = Some((tr("Your settings are saved").into(), "smooth.toml".into(), Instant::now())),
                    find => drop(st.drafts.insert(Field::Find, TextBox::new(find))),
                }
                What::Gadget
            }
            Some(("manager", p)) if p.starts_with("find-") => {
                stage_desk(st);
                st.drafts.insert(Field::Find, TextBox::new(&p[5..]));
                What::Manager(Pane::Overview)
            }
            Some(("manager", p)) => {
                stage_desk(st);
                What::Manager(match p {
                    "backup" => Pane::Backup,
                    "updates" => Pane::Updates,
                    "fix" => Pane::Fix,
                    p => Pane::page(page(p)?),
                })
            }
            Some(("widget", i)) => {
                let i = island(i)?;
                if i == Island::Network {
                    let r = [("explorer", 8.6e5, 1.2e4), ("svchost", 3.4e5, 0.0), ("notepad", 6.1e4, 5.2e4), ("write", 0.0, 2.1e4)];
                    let one = |p: &(&str, f64, f64)| os::stats::Process {
                        exe: format!(r"C:\Windows\{}.exe", p.0),
                        service: if p.0 == "svchost" { "Windows Update".into() } else { String::new() },
                        down: p.1,
                        up: p.2,
                        ..Default::default()
                    };
                    (st.top, st.net_shares) = (r.iter().map(one).collect(), true);
                }
                What::Widget(i)
            }
            Some(("pill", mode)) => {
                if mode != "music" {
                    st.track = None;
                }
                let soon = Instant::now() + Duration::from_secs(60);
                match mode {
                    "toast" => st.toast = st.notes.first().map(|n| Toast { note: n.clone(), until: soon, to: To::Sender }),
                    "agent" => st.agents = Some(vec![agent("Dark theme for the settings", Phase::Question)]),
                    "agents" => st.agents = Some(vec![agent("Dark theme for the settings", Phase::Working), agent("Release notes", Phase::Working)]),
                    "today" => {
                        let note = os::notify::Note {
                            id: 0,
                            app: "Sticky notes".into(),
                            title: tr("Your notes for today").into(),
                            body: format!("{} Call the dentist · Renew the library card", st.clock(9 * 60)),
                            face: None,
                            ..st.notes[0].clone()
                        };
                        st.toast = Some(Toast { note, until: soon, to: To::Stickies });
                    }
                    "note" => {
                        st.rings = vec![os::calls::Call {
                            key: "note 1 0".into(),
                            app: "Sticky notes".into(),
                            title: "Call the dentist before noon".into(),
                            body: st.clock(9 * 60),
                            buttons: [tr("Complete"), tr("Snooze"), tr("Dismiss")].map(String::from).into(),
                            choices: vec![smooth_core::i18n::span(600)],
                            ..Default::default()
                        }];
                    }
                    "call" | "alarm" => {
                        let text = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
                        let call = os::calls::Call { app: "Phone Link".into(), title: "Olek Kowal".into(), body: "Incoming call".into(), buttons: text(&["Answer", "Decline"]), ..Default::default() };
                        let alarm = os::calls::Call {
                            app: "Clock".into(),
                            title: "Good morning".into(),
                            body: "7:30".into(),
                            buttons: text(&["Snooze", "Dismiss"]),
                            choices: text(&["5 minutes", "10 minutes", "1 hour"]),
                            ..Default::default()
                        };
                        st.calls = vec![if mode == "call" { call } else { alarm }];
                    }
                    "code" => {}
                    "volume" => st.volume_until = Some(soon),
                    "timer" => st.timer = Some(Timer { total: 1500, ends: Instant::now() + Duration::from_secs(1112), paused: None, focus: true }),
                    _ => {}
                }
                st.cfg.alerts.agents = Agents::All;
                if mode != "code" {
                    st.code = None;
                }
                match mode {
                    "next" => st.events[0].start = st.now + 720,
                    "join" => (st.events[0].start, st.events[0].link) = (st.now + 300, Some("https://meet.google.com/abc-defg-hij".into())),
                    // It would come before most of the others.
                    _ => (st.events, st.own) = (vec![], vec![]),
                }
                What::Island(Island::Pill)
            }
            _ => return None,
        },
    }])
}

/// The manager next to a running copy.
pub fn stage_desk(st: &mut State) {
    let things = crate::deeds::Things { clips: 41, pictures: 7, todos: 3, events: 1, since: Some(Date::new(2026, 2, 3)), crash: None };
    let since = Some(Date::of(st.now).at(9 * 60 + 12));
    st.desk = Desk { running: true, since, things, before: Some(Version(0, 6, 1)), width: 1920.0, ..Default::default() };
    st.model = Some(Box::new(model(st)));
}

/// The floating clipboard of somebody who keeps two things for good.
pub fn stage_board(st: &mut State) {
    copy(st);
    st.desk = Desk { running: true, choosing: Some(false), ..Default::default() };
    st.stash.items.iter_mut().skip(1).step_by(2).take(2).for_each(|i| i.pinned = true);
    st.clips = st.stash.find("", st.sort);
    st.selected = st.newest();
}

pub fn stage_stickies(st: &mut State) {
    use smooth_core::stickies::{Hand, Look, Paper, Size};
    st.desk = Desk { running: true, ..Default::default() };
    let (now, today) = (st.now, st.today());
    let l = |hand, size, paper| Look { hand, size, bold: false, paper };
    let all = [
        ("Send the invitations", 3, l(Hand::Plain, Size::Normal, Paper::Glass), 2, None, true),
        ("Water the plants", 8, l(Hand::Plain, Size::Normal, Paper::Glass), 1, None, true),
        ("Renew the library card", 6, l(Hand::Plain, Size::Normal, Paper::Glass), 1, Some(1), false),
        ("Pack for the island\n– boots\n– torch", 0, l(Hand::Script, Size::Normal, Paper::Squared), 0, Some(3), false),
        ("Locker 217, second floor #work", 4, l(Hand::Typed, Size::Normal, Paper::Glass), 0, None, false),
        ("Trip to the lake\nhttps://maps.example.com/lake\n#home", 1, l(Hand::Plain, Size::Normal, Paper::Glass), 0, None, false),
        ("Shopping\n☑ oat milk\n☑ coffee\n☐ lemons\n☐ rye bread\n#home", 0, l(Hand::Script, Size::Normal, Paper::Lined), 0, None, false),
        ("Call the dentist before noon", 2, l(Hand::Plain, Size::Large, Paper::Solid), 0, None, false),
    ];
    for (text, colour, look, ago, ahead, done) in all {
        let made = now - ago * smooth_core::date::DAY;
        let Some(id) = st.stickies.add(made, ahead.map(|d| today.add(d))) else { return };
        st.stickies.write(id, text);
        st.stickies.recolour(id, colour);
        st.stickies.restyle(id, look);
        if done {
            st.stickies.complete(id, true, made + 3 * 3600);
        }
        st.drafts.insert(Field::Sticky(id), Field::Sticky(id).with(text));
    }
    let id = st.stickies.all[0].id;
    st.stickies.ring_at(id, Some(today.add(1).at(9 * 60)));
    st.stickies.repeat(id, smooth_core::stickies::Every::Weekdays);
    let trip = st.stickies.all.iter().find(|s| s.title().starts_with("Trip")).map_or(0, |s| s.id);
    st.stickies.picture(trip, "C:\\Windows\\Web\\Wallpaper\\Windows\\img19.jpg", true);
    st.stickies.pin(id, true);
}
/// Some texts under names of their own. Gives back the first of them.
pub fn stage_snippets(st: &mut State) -> u64 {
    let now = st.now;
    st.stash.write(0, "Meeting link", "https://meet.example.com/weekly", now);
    st.stash.write(0, "Thank you", "Thank you for your message. I will get back to you by tomorrow.", now);
    st.stash.write(0, "Address", "Nora Lind\r\n12 Harbour Street\r\n4321 Seaside", now)
}

/// How somebody signs their mails, as another program has copied it.
pub fn signature() -> smooth_core::rich::Rich {
    let (w, h) = (120u32, 120u32);
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    for (i, p) in bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i as u32 % w) as f32 - 59.5, (i as u32 / w) as f32 - 59.5);
        let sail = y < 22.0 && y > -40.0 && (x > 3.0 && x < (y + 40.0) * 0.6 + 3.0 || x < -3.0 && x > -(y + 28.0) * 0.55 - 3.0 && y > -28.0);
        let boat = y > 27.0 && y < 40.0 && x.abs() < 46.0 - (y - 27.0);
        let on = if sail || boat { [255, 255, 255, 255] } else { [191, 95, 31, 255] };
        if x.hypot(y) < 59.0 {
            p.copy_from_slice(&on);
        }
    }
    let png = os::image::png(&os::image::Pixels { w, h, bgra }).unwrap_or_default();
    let html = r##"<table><tr><td><img src="logo" width="72" height="72"></td><td>
        <p style="margin:0;font-family:Georgia,serif;font-size:15pt;color:#1f5fbf"><b>Nora Lind</b></p>
        <p style="margin:0;font-family:Calibri,sans-serif;font-size:11pt;color:#6b7080"><i>Harbour master</i></p></td></tr></table>
        <p style="font-family:Calibri,sans-serif;font-size:11pt;color:#2b2e36"><b>Seaside Harbour</b><br>12 Harbour Street, 4321 Seaside<br>
        <span style="color:#2e7d32">Every boat is welcome.</span> <a href="https://harbour.example.com">harbour.example.com</a></p>"##;
    smooth_core::rich::Rich::read(html, |_| Some(png.clone())).unwrap_or_else(|| smooth_core::rich::Rich::plain("Nora Lind"))
}
/// The same as a snippet that is open.
pub fn stage_signature(st: &mut State) -> u64 {
    let now = st.now;
    stage_snippets(st);
    let looks = Rc::new(signature());
    let id = st.stash.write(0, "My signature", &looks.letters().replace('\n', "\r\n"), now);
    st.stash.dress(id, "0123456789abcdef", 1);
    st.glances.borrow_mut().insert("0123456789abcdef".into(), Some(Rc::new(crate::sheet::Sheet::of(Some(looks.clone())))));
    st.begin_snippet(id, Some(looks));
    id
}

/// Somebody chooses from what is written on a ticket.
fn stage_reader(gfx: &Rc<Gfx>) -> Result<views::words::Reader> {
    use smooth_core::written::{Line, Word, Written};
    const LINES: [(&str, f32, f32, u16, u32); 9] = [
        ("Harbour Line", 64.0, 30.0, 700, 0xffffff),
        ("Boat ticket", 108.0, 19.0, 400, 0xd6e4ff),
        ("From Old Pier to Lighthouse Island", 210.0, 25.0, 600, 0x1d2433),
        ("Saturday, 14 March, leaves at 8:30", 258.0, 21.0, 400, 0x47506a),
        ("Two adults, one bicycle, upper deck", 292.0, 21.0, 400, 0x47506a),
        ("Booking number", 366.0, 17.0, 400, 0x7a839c),
        ("HL 4827 KD 093", 390.0, 32.0, 700, 0x1d2433),
        ("Please be at the second pier 20 minutes before.", 480.0, 18.0, 400, 0x47506a),
        ("Questions? Call 555 0148 or ask on board.", 508.0, 18.0, 400, 0x47506a),
    ];
    let (w, h) = (1040.0f32, 580.0f32);
    let mut lines = vec![];
    let px = gfx.offscreen(w as u32 * 2, h as u32 * 2, 2.0, |p| {
        let col = smooth_core::color::rgb;
        p.fill(rect(0.0, 0.0, w, h), 0.0, col(0xf6f7fb));
        p.fill(rect(0.0, 0.0, w, 164.0), 0.0, col(0x2f5bd0));
        p.fill(rect(740.0, 206.0, 236.0, 320.0), 18.0, col(0xe3e8f5));
        p.icon(crate::ui::g::PLACE, rect(740.0, 206.0, 236.0, 320.0), 96.0, col(0x9aabd8));
        for (text, y, size, weight, c) in LINES {
            let mut x = 60.0;
            let mut words = vec![];
            let space = p.measure("a a", size, weight) - 2.0 * p.measure("a", size, weight);
            for word in text.split(' ') {
                let long = p.measure(word, size, weight);
                p.text(word, rect(x, y, long + 4.0, size * 1.5), crate::ui::Ui::style(size, weight, col(c), smooth_compose::Align::Left));
                words.push(Word { text: word.into(), at: rect(x * 2.0, (y + size * 0.24) * 2.0, long * 2.0, size * 2.0) });
                x += long + space;
            }
            lines.push(Line { words });
        }
    })?;
    let size = (w * 2.0, h * 2.0);
    let mut r = views::words::Reader::new(0, Some(size));
    r.picture = Some(Bitmap::new(size.0 as u32, size.1 as u32, px));
    let found = Written { w: size.0, h: size.1, lines };
    // The number that is needed at the counter.
    let from = found.lines[..6].iter().map(|l| l.words.len()).sum::<usize>();
    r.chosen = Some((from, found.line_of(from).1));
    r.found = views::words::Found::There(found);
    Ok(r)
}

/// Somebody has been copying for a while; the pictures are the ones Windows comes with.
fn copy(st: &mut State) {
    let utc = os::util::now();
    let mut put = |k, ago, p| {
        st.stash.push(k, utc - ago, p);
    };
    let mut at = 86400 * 3;
    for (i, name) in [
        "Screen\\img105",
        "Wallpaper\\ThemeB\\img25",
        "Wallpaper\\ThemeC\\img30",
        "Screen\\img104",
        "Wallpaper\\ThemeD\\img33",
        "Wallpaper\\ThemeA\\img21",
        "Wallpaper\\Windows\\img19",
        "Screen\\img101",
    ]
    .into_iter()
    .enumerate()
    {
        let path = format!("C:\\Windows\\Web\\{name}.jpg");
        if let Ok(Pixels { w, h, .. }) = os::image::load(&path, 4096) {
            let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
            put(StashKind::Image(path), at, Some(Picture { w, h, bytes, shot: i % 2 == 1 }));
            at /= 3;
        }
    }
    put(StashKind::Text("#2f7cf6".into()), 400, None);
    put(
        StashKind::Text("The harbour office opens at eight. Bring the blue folder and both sets of keys, and ask for the tide table at the desk.\n\nThe boat leaves from the second pier.".into()),
        200,
        None,
    );
    put(StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), r"C:\Windows\win.ini".into()]), 120, None);
    put(StashKind::Text("https://www.rust-lang.org/learn".into()), 50, None);
    if let Some(i) = st.stash.items.iter().find(|i| i.shot()) {
        st.shot = Some(Shot { id: i.id, until: Instant::now() + Duration::from_secs(60), away: false });
    }
}

/// The parts of views, each in a file of its own and without the glass, for putting them together elsewhere.
/// `layers.json` says where everything goes. A view can have a value: `pill-volume:0.4`, `search:timer 10`.
fn layers(gfx: &Rc<Gfx>, demo: impl Fn() -> State, mut icons: std::collections::HashMap<String, Option<Rc<Bitmap>>>, dir: &std::path::Path, names: &[&String], scale: f32) -> Result<()> {
    let _ = std::fs::create_dir_all(dir);
    let sh = &gfx.shared;
    let four = |r: Rect| serde_json::json!([r.x, r.y, r.w, r.h]);
    let hex = |c: Color| serde_json::json!([c.r, c.g, c.b, c.a]);
    let mut all = serde_json::Map::new();
    for (n, full) in names.iter().enumerate() {
        let (name, value) = full.split_once(':').unwrap_or((full, ""));
        let mut st = demo();
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            continue;
        };
        let number = value.parse::<f32>().ok();
        match (name, number) {
            ("pill-volume", Some(v)) => st.sound.volume = v,
            ("pill-timer", Some(v)) => st.timer = Some(Timer { total: 600, ends: Instant::now(), paused: None, focus: false }).map(|t| Timer { ends: t.ends + Duration::from_secs_f32(v), ..t }),
            ("switcher", Some(v)) => {
                st.selected = v as usize;
                st.switch.truncate(6);
            }
            ("search", _) if !value.is_empty() => {
                st.drafts.insert(Field::Search, TextBox::new(value));
                st.results = crate::search::results(&st, value);
                st.selected = 0;
            }
            _ => {}
        }
        let mut ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let whole = list.is_empty();
        let parts: Vec<(What, Rect)> = if whole {
            layout::islands(&st, sh, &mut ctx, None).into_iter().map(|(i, r)| (What::Island(i), r)).collect()
        } else {
            let s = views::size(&st, sh, ctx, &list[0]);
            vec![(list[0].clone(), rect(0.0, 0.0, s.0, s.1))]
        };
        for (what, r) in parts {
            let key = match &what {
                What::Island(i) if whole => format!("{full}/{}", format!("{i:?}").to_lowercase()),
                _ => full.to_string(),
            };
            let file = |k: &str| format!("{n}{}{k}.png", if whole { key.rsplit('/').next().unwrap_or("") } else { "" });
            let mut out = Out::default();
            // Twice: the first time finds out which pictures are needed.
            for _ in 0..2 {
                st.icons.borrow_mut().extend(icons.clone());
                let (w, h) = ((r.w * scale).ceil() as u32, (r.h * scale).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale, |p| {
                    p.inner(rect(0.0, 0.0, r.w, r.h), |p| {
                        let mut ui = Ui::new(p, &st, ctx);
                        views::draw(&mut ui, &what);
                        out = ui.out;
                    });
                    if let Some((a, h)) = out.body {
                        p.clip(a);
                        p.inner(rect(a.x, a.y, a.w, h), |p| views::body(&mut Ui::new(p, &st, ctx), &what));
                        p.unclip();
                    }
                })?;
                os::image::save_png(&dir.join(file("")), &Pixels { w, h, bgra })?;
                for k in st.wanted.borrow_mut().drain() {
                    icons.entry(k.clone()).or_insert_with(|| crate::icons::load(&k, None).map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                }
            }
            let mut sprites = vec![];
            for (i, s) in out.sprites.iter().enumerate() {
                let (w, h) = ((s.r.w * scale * 1.5).ceil() as u32, (s.r.h * scale * 1.5).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale * 1.5, |p| draw_sprite(p, &st.pal, &s.draw, p.area()))?;
                let name = file(&format!("-{i}"));
                os::image::save_png(&dir.join(&name), &Pixels { w, h, bgra })?;
                sprites.push(serde_json::json!({ "key": s.key, "at": four(s.r), "file": name }));
            }
            let view = serde_json::json!({
                "file": file(""), "at": four(r), "radius": views::radius(&st, &what, r), "sprites": sprites,
                "ring": out.ring.map(|(r, q)| serde_json::json!([r.x, r.y, r.w, r.h, q])),
                "wave": out.wave.map(|(r, c)| serde_json::json!({ "at": four(r), "colour": hex(c) })),
                "caret": out.caret.map(four),
                "windows": out.thumbs.iter().map(|(h, r)| serde_json::json!({ "id": h, "at": four(*r) })).collect::<Vec<_>>(),
                "spots": out.spots.iter().map(|s| serde_json::json!({ "name": s.label, "at": four(s.r) })).collect::<Vec<_>>(),
            });
            all.insert(key, view);
        }
        let p = &st.pal;
        all.insert("palette".into(), serde_json::json!({ "accent": hex(p.accent), "text": hex(p.text), "dim": hex(p.dim), "rim": hex(p.rim), "top": hex(p.tint.0), "bottom": hex(p.tint.1) }));
    }
    let _ = std::fs::write(dir.join("layers.json"), serde_json::Value::Object(all).to_string());
    Ok(())
}

fn new_version(newer: bool) -> Update {
    let own = Version::own();
    let item = |t: &str| Note::Item(t.into());
    let notes = vec![
        Note::Head("New".into()),
        item("Smooth updates itself: the pill tells when there is a new version, one click brings it."),
        item("Windows can be moved to another screen by dragging their preview."),
        Note::Head("Better".into()),
        item("Alt+Tab lays windows out wider than tall."),
        item("Notifications show the picture of whoever wrote."),
    ];
    let version = if newer { Version(own.0, own.1 + 1, 0) } else { own };
    let release = Release { version, notes, url: String::new(), api: String::new(), size: 1, sum: String::new(), signature: String::new(), page: String::new() };
    Update { release: Some(release), stage: Stage::Rest, looked: Some(Date::new(2026, 5, 14).at(16 * 60)) }
}

fn agent(title: &str, phase: Phase) -> Agent {
    Agent { id: title.into(), title: title.into(), project: "Notes".into(), run: String::new(), phase }
}

pub fn glass(p: &mut Painter, st: &State, r: Rect, radius: f32) {
    for i in (1..=14).rev() {
        let g = i as f32 * 1.6;
        p.fill(rect(r.x - g, r.y - g + 5.0, r.w + 2.0 * g, r.h + 2.0 * g), radius + g, Color::BLACK.alpha(if st.pal.dark { 0.018 } else { 0.007 }));
    }
    p.fill_gradient(r, radius, &[(0.0, st.pal.tint.0), (1.0, st.pal.tint.1)], false);
    p.stroke(r, radius, 1.0, st.pal.rim);
}

/// One view the way the compositor would show it.
pub fn view(p: &mut Painter, st: &State, ctx: Ctx, w: &What, r: Rect) -> Out {
    let mut out = Out::default();
    p.inner(r, |p| {
        let mut ui = Ui::new(p, st, ctx);
        views::draw(&mut ui, w);
        out = ui.out;
        if let Some((r, q)) = out.ring {
            p.stroke(r, q, 2.0, st.pal.accent);
        }
        for s in &out.sprites {
            draw_sprite(p, &st.pal, &s.draw, s.r);
        }
        if let Some((r, c)) = out.wave {
            for i in 0..5 {
                let h = r.h * [0.45, 0.8, 1.0, 0.6, 0.3][i];
                p.fill(rect(r.x + i as f32 * 5.6, r.cy() - h / 2.0, 3.4, h), 1.7, c);
            }
        }
        if let Some((r, t, s)) = &out.marquee {
            p.text(t, *r, *s);
        }
        if let Some(r) = out.caret {
            p.fill(r, 0.8, st.pal.accent);
        }
        for (_, r) in &out.thumbs {
            p.fill_gradient(*r, 9.0, &[(0.0, rgb(0x2b3350)), (1.0, rgb(0x10131f))], false);
        }
        if let Some((r, h)) = out.body {
            p.clip(r);
            p.inner(rect(r.x, r.y, r.w, h), |p| {
                let mut ui = Ui::new(p, st, ctx);
                views::body(&mut ui, w);
                let o = ui.out;
                if let Some((r, q)) = o.ring {
                    p.stroke(r, q, 2.0, st.pal.accent);
                }
                if let Some(c) = o.caret {
                    p.fill(c, 0.8, st.pal.accent);
                }
            });
            p.unclip();
        }
    });
    out
}
fn paint(gfx: &Rc<Gfx>, st: &State, list: &[What], scale: f32, screen: bool) -> Result<(u32, u32, Vec<u8>)> {
    let sh = &gfx.shared;
    let mut ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
    if let Some(What::Manager(_)) = list.first() {
        (ctx.w, ctx.h) = views::manager::SIZE;
    }
    let edge = st.cfg.bar.edge;
    let (w, h) = match list.first() {
        _ if screen => (ctx.w, ctx.h),
        None if edge.upright() => (130.0, ctx.h),
        None => (ctx.w, 130.0),
        Some(x) => {
            let s = views::size(st, sh, ctx, x);
            (s.0 + 80.0, s.1 + 80.0)
        }
    };
    let (pw, ph) = ((w * scale) as u32, (h * scale) as u32);
    let px = gfx.offscreen(pw, ph, scale, |p| {
        match &st.wallpaper {
            Some(b) => p.image(b, p.area(), 0.0, 1.0),
            None => p.fill_gradient(p.area(), 0.0, &[(0.0, rgb(0x3a4a7a)), (1.0, rgb(0xb0688c))], true),
        }
        if screen || list.is_empty() {
            for (i, r) in layout::islands(st, sh, &mut ctx, None) {
                let r = r.offset(if edge == Edge::Right { w - ctx.w } else { 0.0 }, if edge == Edge::Bottom { h - ctx.h } else { 0.0 });
                let what = What::Island(i);
                glass(p, st, r, views::radius(st, &what, r));
                view(p, st, ctx, &what, r);
            }
        }
        if let Some(x) = list.first() {
            let r = if screen { layout::middle(ctx, views::size(st, sh, ctx, x)) } else { rect(40.0, 40.0, w - 80.0, h - 80.0) };
            if *x == What::Clock {
                views::clock::under(p, st, r);
            } else {
                glass(p, st, r, views::radius(st, x, r));
            }
            view(p, st, ctx, x, r);
        }
    })?;
    Ok((pw, ph, px))
}

/// A Windows with some of it switched off, and one switch of every kind.
pub fn stage_debloat() -> crate::debloat::Found {
    use crate::debloat::{Found, Is};
    use smooth_core::debloat::{Extra, Fit, Id, State};
    use smooth_core::startup::Now;
    let is = |id| match id {
        Id::EdgeBoost | Id::EdgeBackground | Id::StartTips => State::On,
        Id::AdId => State::Already,
        Id::Suggested => State::Overtaken,
        Id::Web => State::Unfit(Fit::Old),
        Id::Telemetry => State::Unfit(Fit::Edition),
        _ => State::Off,
    };
    let apps = vec![(Extra::Widgets, Is::There(Now::Takes(96 << 20))), (Extra::Teams, Is::There(Now::Stopped)), (Extra::Clipchamp, Is::Going), (Extra::News, Is::Gone)];
    Found { states: Id::ALL.into_iter().map(|id| (id, is(id))).collect(), lost: false, apps }
}

/// Programs nobody has, that start with Windows.
pub fn stage_startup() -> Vec<smooth_core::startup::Entry> {
    use smooth_core::startup::*;
    let e = |place, name: &str, path: &str, on, now| Entry { key: Some(Key::new(place, name)), name: name.into(), path: path.into(), on: Some(on), now, ..Default::default() };
    const MB: u64 = 1 << 20;
    let mut all = vec![
        e(Place::Run, "Harbour Mail", r"C:\Program Files\Harbour Mail\mail.exe", false, Now::Stopped),
        e(Place::Folder, "Tide Table", r"C:\Program Files\Tide Table\tides.exe", true, Now::Takes(84 * MB)),
        e(Place::Run, "Lantern Chat", r"C:\Users\Ada\AppData\Local\Programs\Lantern Chat\Lantern Chat.exe", true, Now::Takes(412 * MB)),
        e(Place::Run, "Old Notebook", r"D:\Old Notebook\notebook.exe", true, Now::Stopped),
        e(Place::AllRun, "Sound Driver", r"C:\Program Files\Sound Driver\tray.exe", true, Now::Takes(61 * MB)),
        e(Place::AllRun32, "Printer Status", r"C:\Program Files (x86)\Printer Status\status.exe", false, Now::Stopped),
    ];
    (all[0].back, all[5].back) = (Back::Yes, Back::Yes);
    all[3].gone = true;
    arrange(&mut all);
    all
}

/// What the manager has in its picture: a made-up day, with the settings and the apps there are.
pub fn model(st: &State) -> State {
    let mut m = demo(st.pal.dark, None, None);
    // What it was made with is replaced each time.
    m.wallpapers.clear();
    (m.code, m.wifi_ask, m.net.failed) = (None, None, None);
    // That day is today.
    let later = Date::of(st.now).days() - Date::of(m.now).days();
    for e in &mut m.events {
        (e.start, e.end) = (e.start + later * 86400, e.end + later * 86400);
    }
    m.own.iter_mut().for_each(|e| e.start += later * 86400);
    renew(&mut m, st);
    m
}
pub fn renew(m: &mut State, st: &State) {
    let own = (m.stats.clone(), m.battery);
    (m.cfg, m.look, m.pal, m.accent) = (st.cfg.clone(), st.look, st.pal, st.accent);
    m.wallpaper.clone_from(&st.wallpaper);
    (m.now, m.day) = (st.now, Date::of(st.now));
    (m.main, m.monitor, m.active) = (st.main, st.main, st.active);
    m.user.clone_from(&st.user);
    m.names.clone_from(&st.names);
    if !st.apps.is_empty() {
        m.apps.clone_from(&st.apps);
        m.tasks.clone_from(&st.tasks);
        (m.wins, m.owner) = (st.wins.clone(), st.owner.clone());
        m.attention.clear();
    }
    m.stats = if st.stats.mem_total > 0 { st.stats.clone() } else { own.0 };
    m.battery = st.battery;
    if !st.accounts.is_empty() {
        m.accounts.clone_from(&st.accounts);
    }
}

/// A made-up day, so that every view has something to show.
pub fn demo(dark: bool, wall: Option<&str>, accent: Option<Color>) -> State {
    let mut cfg = Config::default();
    cfg.general.name = "Ada".into();
    cfg.bar.order = vec![Island::Wallpaper, Island::Github, Island::Cpu, Island::Memory, Island::Status, Island::Pill, Island::Apps, Island::Ai, Island::Disk, Island::ShowDesktop];
    cfg.weather.town = Some(Town { name: "Kraków".into(), region: "Małopolskie, Polska".into(), lat: 50.0, lon: 20.0, zone: String::new() });
    cfg.feeds.github = "ada".into();
    cfg.bar.hidden_apps = vec!["Hidden".into()];
    let mut st = State::new(cfg, os::util::SystemLook { dark, transparency: true, animations: true, h24: true, language: "en", accent: None });
    let day = Date::new(2026, 5, 14);
    (st.now, st.day) = (day.at(16 * 60 + 29), day);
    st.user = "Ada Nowak".into();
    let picture = match wall {
        Some(f) => os::image::load(f, if accent.is_some() { 4096 } else { 480 }).ok(),
        None => None,
    };
    if let (None, Some(a)) = (&picture, accent) {
        st.accent = a;
        st.cfg.bar.order.retain(|i| *i != Island::Wallpaper);
    }
    if let Some(mut p) = picture {
        match accent {
            Some(a) => {
                st.accent = a;
                st.cfg.bar.order.retain(|i| *i != Island::Wallpaper);
            }
            None => {
                st.accent = smooth_core::color::accent(&p.rgba()).unwrap_or(st.accent);
                p.blur(9);
            }
        }
        st.wallpaper = Some(Bitmap::new(p.w, p.h, p.bgra));
    }
    st.pal = Palette::new(dark, st.accent, st.cfg.look.tint);
    let app = |id: &str, name: &str, t: &str| os::apps::App { id: id.into(), name: name.into(), target: t.into(), ..Default::default() };
    st.apps = vec![
        app("Microsoft.Windows.Explorer", "Explorer", ""),
        app("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Notepad", ""),
        app("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "Calculator", ""),
        app("Microsoft.Paint_8wekyb3d8bbwe!App", "Paint", ""),
        app("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "Terminal", ""),
        app("MSEdge", "Microsoft Edge", ""),
        app("Notes", "Notes", ""),
        app("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel", "Settings", ""),
    ];
    let notes = &mut st.apps[6];
    (notes.target, notes.remove) = (r"C:\Program Files\Notes\notes.exe".into(), Remove::Entry(Entry { name: "Notes".into(), ..Default::default() }));
    let ids: Vec<String> = st.apps.iter().map(|a| a.id.clone()).collect();
    st.taskbar_pins = ids[..5].to_vec();
    st.tasks = ids
        .iter()
        .enumerate()
        .map(|(i, id)| Task { id: id.clone(), windows: if i % 2 == 0 { (0..1 + i as isize / 3).map(|k| (i * 10) as isize + k + 1).collect() } else { vec![] }, pinned: i < 5 })
        .collect();
    for t in &st.tasks {
        for w in &t.windows {
            st.owner.insert(*w, t.id.clone());
            let title = match w {
                1 => "Pictures",
                21 => "Calculator",
                41 => "cargo build",
                42 => "~/projects",
                61 => "Packing list",
                62 => "Recipes",
                _ => "Ideas for the garden",
            };
            st.wins.push(os::wins::Win { hwnd: *w, title: title.into(), aumid: t.id.clone(), exe: String::new(), pid: 1, minimized: w % 4 == 3, monitor: 1 });
        }
    }
    st.active = 21;
    st.attention.insert(61);
    st.switch = st.wins.iter().map(|w| w.hwnd).collect();
    st.selected = 1;
    let mut cover = vec![];
    for y in 0..96u32 {
        for x in 0..96u32 {
            let d = ((x as f32 - 60.0).hypot(y as f32 - 38.0) / 26.0).min(1.0);
            cover.extend_from_slice(&[(150.0 - 70.0 * d) as u8, (120.0 + 60.0 * (1.0 - d)) as u8, (240.0 - 60.0 * d - y as f32 * 0.6) as u8, 255]);
        }
    }
    let cover = Arc::new(Pixels { w: 96, h: 96, bgra: cover });
    let tint = smooth_core::color::accent(&cover.rgba());
    st.cover = Some((cover.clone(), Bitmap::new(96, 96, cover.bgra.clone()), tint));
    st.track = Some(os::media::Track {
        app: "MSEdge".into(),
        title: "Northern Lights".into(),
        artist: "The Quiet Hours".into(),
        cover: Some(cover),
        playing: true,
        position: 83.0,
        duration: 214.0,
        at: Instant::now(),
        can_next: true,
        can_prev: true,
        can_seek: true,
        sources: 2,
    });
    let dev = |id: &str, name: &str, h| os::audio::Device { id: id.into(), name: name.into(), headphones: h };
    let ses = |exe: &str, volume, muted| os::audio::Session { exe: exe.into(), volume, muted, playing: true };
    st.sound = os::audio::Sound {
        volume: 0.62,
        muted: false,
        device: "a".into(),
        devices: vec![dev("a", "Headphones", true), dev("b", "Desk speakers", false)],
        sessions: vec![ses(r"C:\Windows\explorer.exe", 0.8, false), ses(r"C:\Windows\notepad.exe", 0.4, true), ses("", 0.5, false)],
    };
    let wifi = |s: &str, signal, secure, known, connected| os::net::Wifi { ssid: s.into(), signal, secure, known, connected, profile: String::new() };
    let bt = |n: &str, connected, battery| os::net::Bluetooth { name: n.into(), connected, battery };
    st.net = os::net::Net {
        online: true,
        name: "Lighthouse".into(),
        wireless: true,
        bars: 3,
        wifi: Some(true),
        scanning: false,
        bluetooth: Some(true),
        networks: vec![wifi("Lighthouse", 90, true, true, true), wifi("Harbour Guest", 70, false, false, false), wifi("Library", 40, true, false, false)],
        blocked: false,
        failed: Some("Harbour Guest".into()),
        devices: vec![bt("Headphones", true, Some(80)), bt("Keyboard", false, None)],
    };
    st.wifi_ask = Some("Library".into());
    st.battery = Some(os::power::Battery { percent: 78, charging: false, plugged: false, saver: false, minutes: Some(312) });
    st.screens = vec![os::power::Screen { monitor: 1, level: 0.7 }];
    st.mode = Some(os::power::Mode::Balanced);
    st.plans = vec![os::power::Plan { id: 1, name: "Balanced".into(), active: true }, os::power::Plan { id: 2, name: "High performance".into(), active: false }];
    const GB: u64 = 1 << 30;
    let disk = |letter, label: &str, free, total, busy| os::stats::Disk { letter, label: label.into(), free: free * GB, total: total * GB, busy, ..Default::default() };
    let card = |name: &str, load, used, total| os::gpu::Gpu { name: name.into(), load, used: used * GB, total: total * GB };
    st.desktops = os::desktops::Desktops { names: vec![String::new(), tr("Work").into(), String::new()], now: 1 };
    st.stats = os::stats::Stats {
        cpu: 0.41,
        mem_used: 27 * GB,
        mem_total: 32 * GB,
        disks: vec![disk('C', "", 296, 953, 0.23), disk('D', "Games", 120, 1862, 0.04)],
        down: 1.4e6,
        up: 9.2e4,
        gpus: vec![card("Harbour RX 40", 0.34, 3, 8), card("Built-in graphics", 0.06, 1, 6)],
    };
    st.gpu = (0..60).map(|i| 0.22 + 0.14 * (i as f32 * 0.22).sin() + if i % 17 < 3 { 0.2 } else { 0.0 }).collect();
    st.cpu = (0..60).map(|i| 0.25 + 0.2 * (i as f32 * 0.35).sin().abs() + if i % 13 == 0 { 0.25 } else { 0.0 }).collect();
    st.traffic = (0..60).map(|i| (6e5 + 5e5 * (i as f32 * 0.3).sin(), 1e5 + 8e4 * (i as f32 * 0.5).cos())).collect();
    st.top = [("explorer", 0.12, 900), ("notepad", 0.06, 420), ("regedit", 0.02, 300), ("write", 0.01, 210), ("hh", 0.01, 120), ("splwow64", 0.0, 80)]
        .iter()
        .map(|p| os::stats::Process { exe: format!(r"C:\Windows\{}.exe", p.0), cpu: p.1, memory: p.2 << 20, ..Default::default() })
        .collect();
    let utc = os::util::now();
    let note = |id, app: &str, aumid: &str, title: &str, body: &str, ago| os::notify::Note {
        id,
        app: app.into(),
        aumid: aumid.into(),
        title: title.into(),
        body: body.into(),
        at: utc - ago,
        face: None,
        link: None,
        rings: false,
    };
    st.notes = vec![
        note(1, "Mail", "MSEdge", "Olek Kowal", "Are we still on for tomorrow? I can bring the prints.", 240),
        note(2, "Calendar", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Design review", "Starts in 15 minutes in the small room", 3000),
    ];
    st.code = Some(Code { digits: "482913".into(), from: "Messages".into(), copied: false, until: Instant::now() + Duration::from_secs(60) });
    for (t, k) in [
        (500, StashKind::Text("https://www.rust-lang.org/learn".into())),
        (90, StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), "b".into()])),
        (40, StashKind::Text("Meet at the north entrance, 13:00".into())),
        (5, StashKind::Code { code: "482913".into(), from: "Messages".into() }),
    ] {
        st.stash.push(k, utc - t, None);
    }
    st.stash.items[1].pinned = true;
    st.todos = [("Send the invoice", false), ("Water the plants", false), ("Book train tickets", true)].iter().map(|t| Todo { text: t.0.into(), done: t.1, day }).collect();
    let ev = |t: &str, place: &str, d: i64, m: i64, len: i64| Event { title: t.into(), place: place.into(), start: day.add(d).at(m), end: day.add(d).at(m + len), all_day: false, link: None };
    st.events = vec![ev("Design review", "Small room", 0, 990, 45), ev("Dinner with Ola", "", 0, 1140, 90), ev("Dentist", "", 2, 600, 30), ev("Release day", "", 4, 540, 60)];
    st.own = vec![OwnEvent::new("Call the bank".into(), day, Some(17 * 60 + 30))];
    st.weather = Some(Weather {
        temp: 17.0,
        feels: 15.4,
        wind: 14.0,
        humidity: 62.0,
        sky: Sky::Partly,
        day: true,
        hours: (0..24).map(|i| (((16 + i) % 24) as u8, 17.0 - i as f32 * 0.4, if i % 5 == 3 { Sky::Rain } else { Sky::Partly }, i as f32 * 7.0 % 60.0)).collect(),
        days: (0..7).map(|i| (day.add(i), 6.0 + i as f32, 15.0 + (i % 3) as f32 * 2.0, [Sky::Partly, Sky::Rain, Sky::Clear][i as usize % 3])).collect(),
    });
    let win = |label: &str, used, left, length| Window { label: label.into(), used, resets_at: utc + left, length };
    let plan = |id: &str, name: &str, maker: &str, windows, ago| Plan { id: id.into(), name: name.into(), maker: maker.into(), windows, seen: utc - ago, spare: 0 };
    st.accounts = vec![
        plan("claude", "Claude", "Claude", vec![win("", 58.0, 7200, 18000), win("", 34.0, 4 * 86400, 7 * 86400)], 0),
        plan("codex", "Codex", "Codex", vec![win("", 81.0, 9000, 18000), win("", 61.0, 2 * 86400, 7 * 86400)], 4000),
    ];
    st.found = crate::jobs::Found { t3: Some(2), claude: true, ..Default::default() };
    st.github = (0..200).map(|i| (day.add(i - 199), [0, 2, 1, 3, 4, 0, 1][(i * i) as usize % 7], (i * i) as u32 % 7 * 2)).map(|(d, l, n)| (d, l, if l == 0 { 0 } else { n.max(1) })).collect();
    for d in 0..7 {
        for (i, a) in ids.iter().enumerate().take(5) {
            st.screen.add(day.add(-d), a, 900 * (5 - i as i64) + d * 700);
        }
    }
    st.recent = vec![("notepad.exe".into(), r"C:\Windows\notepad.exe".into()), ("win.ini".into(), r"C:\Windows\win.ini".into())];
    st.wallpapers = os::wallpaper::choices(12);
    st.towns = vec![];
    st
}
