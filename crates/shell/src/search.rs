//! What typing in Start finds.
use crate::state::*;
use crate::ui::g;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_core::{calc, quickadd, search};

/// Pages of Windows settings people look for, with words they might type.
const PAGES: &[(&str, &str, char)] = &[
    ("Display", "ms-settings:display", g::SCREEN),
    ("Sound", "ms-settings:sound", g::SPEAKER),
    ("Bluetooth and devices", "ms-settings:bluetooth", g::BLUETOOTH),
    ("Wi-Fi", "ms-settings:network-wifi", g::WIFI[4]),
    ("Network and internet", "ms-settings:network", g::NETWORK),
    ("Wallpaper", "ms-settings:personalization-background", g::PICTURE),
    ("Colours", "ms-settings:personalization-colors", g::BRUSH),
    ("Installed apps", "ms-settings:appsfeatures", g::APPS),
    ("Default apps", "ms-settings:defaultapps", g::APPS),
    ("Startup apps", "ms-settings:startupapps", g::APPS),
    ("Windows Update", "ms-settings:windowsupdate", g::RESTART),
    ("Power and sleep", "ms-settings:powersleep", g::POWER),
    ("Storage", "ms-settings:storagesense", g::DISK),
    ("Mouse", "ms-settings:mousetouchpad", g::SETTINGS),
    ("Keyboard", "ms-settings:easeofaccess-keyboard", g::KEYBOARD),
    ("Language and region", "ms-settings:regionlanguage", g::GLOBE),
    ("Date and time", "ms-settings:dateandtime", g::CLOCK),
    ("Printers and scanners", "ms-settings:printers", g::FILE),
    ("Accounts", "ms-settings:yourinfo", g::PERSON),
    ("Privacy and security", "ms-settings:privacy", g::SHIELD),
    ("Windows Security", "windowsdefender:", g::SHIELD),
    ("Night light", "ms-settings:nightlight", g::NIGHT),
    ("Taskbar", "ms-settings:taskbar", g::APPS),
    ("About this PC", "ms-settings:about", g::INFO),
];

fn hit(title: &str, sub: &str, icon: IconRef, kind: &'static str, act: Act, score: i32) -> Hit {
    Hit { title: title.into(), sub: sub.into(), icon, act, kind, more: vec![], score }
}

pub fn app_hit(st: &State, id: &str, score: i32) -> Hit {
    let key = st.cfg.bar.icons.get(id).cloned().unwrap_or(id.into());
    let game = id.starts_with("steam:");
    let mut h = hit(&st.app_name(id), "", IconRef::App(key), if game { tr("Game") } else { tr("App") }, Act::Launch(id.into()), score);
    h.more = with_app(st, id).concat();
    h
}
/// Where the program of an app is.
pub fn place(st: &State, id: &str) -> Option<(char, &'static str, Act)> {
    let a = st.app(id);
    let act = match a {
        // A pinned program goes by its path.
        None if id.contains(":\\") => Act::Reveal(id.into()),
        Some(a) if a.target.contains(":\\") => Act::Reveal(a.target.clone()),
        Some(a) if !a.place.is_empty() => Act::Url(a.place.clone()),
        _ => return None,
    };
    Some((g::FOLDER, tr("Open file location"), act))
}
/// A browser can open a window that keeps no history.
pub fn private(st: &State, id: &str) -> Option<(char, &'static str, Act)> {
    // A site that was made an app shares the program of its browser, but is none.
    if id.contains("_crx_") {
        return None;
    }
    let running = || st.wins.iter().find(|w| st.tasks.iter().any(|t| t.id == id && t.windows.contains(&w.hwnd))).map(|w| w.exe.clone());
    let exe = match st.app(id) {
        Some(a) if !a.target.is_empty() => a.target.clone(),
        _ if id.contains(":\\") => id.into(),
        // Windows does not let anyone start what is in the folder of a package by its path.
        _ => running().filter(|e| !e.contains("\\WindowsApps\\"))?,
    };
    smooth_core::search::private_window(&exe)?;
    Some((g::PRIVATE, tr("New private window"), Act::Private(id.into(), exe)))
}
/// What else can be done with an app: to run it, to have it at hand, to be rid of it.
pub fn with_app(st: &State, id: &str) -> [Vec<(char, &'static str, Act)>; 3] {
    let mut run: Vec<_> = private(st, id).into_iter().collect();
    if !id.starts_with("steam:") {
        run.push((g::SHIELD, tr("Run as administrator"), Act::Admin(id.into())));
    }
    run.extend(place(st, id));
    if let Some((family, _)) = id.split_once('!') {
        run.push((g::SETTINGS, tr("App settings"), Act::Url(format!("ms-settings:appsfeatures-app?{family}"))));
    }
    let mut v = vec![];
    let start = crate::views::start::pinned(st).iter().any(|p| p == id);
    v.push(if start { (g::UNPIN, tr("Unpin from Start"), Act::StartPin(id.into(), false)) } else { (g::PIN, tr("Pin to Start"), Act::StartPin(id.into(), true)) });
    let bar = st.pins().iter().any(|p| p == id);
    v.push(if bar { (g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.into())) } else { (g::PIN, tr("Pin to the bar"), Act::Pin(id.into())) });
    let gone = match st.app(id).map_or(&Remove::No, |a| &a.remove) {
        Remove::No => vec![],
        // Steam asks by itself, and the list of Windows has a button of its own.
        Remove::Steam(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Uninstall(id.into()))],
        Remove::List => vec![(g::DELETE, tr("Uninstall…"), Act::Url("ms-settings:appsfeatures".into()))],
        Remove::Package(_) | Remove::Entry(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Open(What::Menu(Menu::Uninstall(id.into()))))],
    };
    [run, v, gone]
}
/// After something was pinned or unpinned, with the results still on the screen.
pub fn pins_changed(st: &mut State) {
    let more: Vec<_> = st.results.iter().map(|h| if let Act::Launch(id) = &h.act { Some(with_app(st, id).concat()) } else { None }).collect();
    for (h, more) in st.results.iter_mut().zip(more) {
        h.more = more.unwrap_or(std::mem::take(&mut h.more));
    }
}
/// `i` is its place among the files, which are in order already.
pub fn file_hit(f: &smooth_platform::files::Hit, i: usize) -> Hit {
    use smooth_core::files::{kind, shown, Kind};
    let dir = std::path::Path::new(&f.path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let kind = match kind(&f.name, f.folder) {
        Kind::Folder => tr("Folder"),
        Kind::File => tr("File"),
        Kind::Program => tr("Program"),
        Kind::Script => tr("Script"),
        Kind::Shortcut => tr("Shortcut"),
    };
    let mut h = hit(&shown(&f.name), &shown(&dir), IconRef::File(f.path.clone()), kind, Act::OpenFile(f.path.clone(), f.folder), FILE - i.min(9) as i32);
    h.more = vec![(g::FOLDER, tr("Show in folder"), Act::Reveal(f.path.clone())), (g::COPY, tr("Copy the path"), Act::Copy(f.path.clone()))];
    h
}

pub fn task_manager() -> String {
    smooth_platform::util::system("Taskmgr.exe").to_string_lossy().into_owned()
}

/// Everything that can be answered at once. Files arrive later, from `file_hit`.
pub fn results(st: &State, query: &str) -> Vec<Hit> {
    let q = query.trim();
    if q.is_empty() {
        return vec![];
    }
    let mut v = vec![];
    let comma = smooth_platform::util::decimal_comma();
    if let Some(x) = calc::eval(q, comma) {
        let s = calc::show(x, comma);
        v.push(hit(&s, q, IconRef::Glyph(g::CALC), tr("Result"), Act::Copy(s.replace(' ', "")), 1000));
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    if let Some(s) = quickadd::timer(q) {
        v.push(hit(&format!("{} {}", tr("Timer"), smooth_core::i18n::exact(s)), "", IconRef::Glyph(g::TIMER), tr("Command"), Act::Timer(s), 990));
    }
    if let Some((name, url)) = search::shortcut(q) {
        v.push(hit(&format!("{}: {}", name, words[1..].join(" ")), "", IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(url), 950));
    }
    for a in &st.apps {
        if let Some(s) = search::score(q, &a.name) {
            // Something already open or pinned is more likely to be meant.
            let known = st.tasks.iter().any(|t| t.id == a.id) as i32 * 25;
            v.push(app_hit(st, &a.id, s + known));
        }
    }
    let commands: [(&'static str, char, Act); 13] = [
        ("Settings", g::SETTINGS, Act::Open(What::Settings(Page::General))),
        ("Lock", g::LOCK, Act::Session(Session::Lock)),
        ("Sleep", g::MOON, Act::Session(Session::Sleep)),
        ("Restart", g::RESTART, Act::Session(Session::Restart)),
        ("Shut down", g::POWER, Act::Session(Session::ShutDown)),
        ("Sign out", g::SIGN_OUT, Act::Session(Session::SignOut)),
        ("Focus", g::FOCUS, Act::Focus),
        ("Quick settings", g::SETTINGS, Act::Open(What::Quick(Quick::Main))),
        ("Screenshot", g::PICTURE, Act::Url("ms-screenclip:".into())),
        ("Clipboard", g::STASH, Act::Open(What::Clips)),
        ("Colour picker", g::PICKER, Act::ColorPicker),
        ("Task Manager", g::SPEED, Act::Url(task_manager())),
        ("Weather", g::SUN, Act::Open(What::Weather)),
    ];
    for (name, glyph, act) in commands {
        if name == "Weather" && st.weather.is_none() {
            continue;
        }
        if let Some(s) = search::score(q, tr(name)).max(search::score(q, name)) {
            v.push(hit(tr(name), smooth_core::APP, IconRef::Glyph(glyph), tr("Command"), act, s - 30));
        }
    }
    for (name, url, glyph) in PAGES {
        if let Some(s) = search::score(q, tr(name)).max(search::score(q, name)) {
            v.push(hit(tr(name), tr("Windows settings"), IconRef::Glyph(*glyph), tr("Settings"), Act::Url(url.to_string()), s - 45));
        }
    }
    for w in &st.wins {
        if q.chars().count() >= 3 {
            if let Some(s) = search::score(q, &w.title).filter(|s| *s > 100) {
                let id = st.owner.get(&w.hwnd).cloned().unwrap_or_default();
                v.push(hit(&w.title, &st.app_name(&id), IconRef::App(id), tr("Open window"), Act::Window(w.hwnd), s - 70));
            }
        }
    }
    for s in st.stickies.all.iter().filter(|s| !s.locked && !s.blank()) {
        // Its first line counts for more than the rest.
        let title = crate::notes::title(s);
        let score = search::score(q, &title).map(|x| x - 40).or_else(|| search::score(q, &s.text).filter(|_| q.chars().count() >= 3).map(|_| 60));
        if let Some(x) = score {
            let sub = if s.open() { tr("Sticky note") } else { tr("Completed") };
            v.push(hit(&title, sub, IconRef::Glyph(g::NOTE), tr("Notes"), Act::StickyGo(s.id), x));
        }
    }
    if let Some(u) = search::as_url(q) {
        v.push(hit(q, tr("Open in the browser"), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(u), if search::could_be_file(q) { MAYBE } else { 940 }));
    }
    let e = st.cfg.search.engine;
    v.push(hit(q, &tr("Search with {}").replace("{}", e.name()), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(e.url(q)), WEB));
    sort(&mut v);
    v
}
pub fn sort(v: &mut [Hit]) {
    v.sort_by(|a, b| b.score.cmp(&a.score).then(a.title.len().cmp(&b.title.len())));
    // However much was found: the last row in sight is the way out.
    const LAST: usize = crate::views::start::ROWS - 1;
    if let Some(i) = v.iter().position(web).filter(|i| *i > LAST) {
        v[LAST..=i].rotate_right(1);
    }
}
/// The rank of the first file, and room for the others below it.
const FILE: i32 = 60;
/// The rank of the search in the web.
const WEB: i32 = 40;
/// That of an address that may as well be the name of a file: under the files, if there are any.
const MAYBE: i32 = 45;
fn web(h: &Hit) -> bool {
    h.score == WEB && matches!(h.act, Act::Url(_))
}
/// Where the one that was chosen is `now`. Somebody may press Enter at any moment, and means what they saw. Only the way to the
/// web that stood there because nothing else was found yet gives way to what is found.
pub fn again(now: &[Hit], was: &[Hit], selected: usize) -> usize {
    let chosen = was.get(selected).filter(|h| selected > 0 || h.score > MAYBE || !matches!(h.act, Act::Url(_)));
    chosen.and_then(|c| now.iter().position(|h| h.act == c.act && h.title == c.title)).unwrap_or(0)
}
/// Recompute search results after the app list changed, keeping file hits that arrived earlier.
pub fn refresh(st: &State, query: &str, previous: &[Hit]) -> Vec<Hit> {
    let mut v = results(st, query);
    if !v.is_empty() {
        v.extend(previous.iter().filter(|h| matches!(h.icon, IconRef::File(_))).cloned());
        sort(&mut v);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.apps = ["Notepad", "Notion", "Steam", "Calculator"].iter().map(|n| smooth_platform::apps::App { id: n.to_lowercase(), name: n.to_string(), ..Default::default() }).collect();
        st
    }
    #[test]
    fn a_browser_offers_a_private_window_and_nothing_else_does() {
        let _english = crate::render::english();
        let mut st = state();
        let (chrome, note) = (r"C:\Google\chrome.exe", r"C:\Windows\notepad.exe");
        st.apps[0].target = note.into();
        st.apps[1].target = chrome.into();
        let has = |st: &State, id: &str| private(st, id).map(|p| p.2);
        assert_eq!(has(&st, "notepad"), None);
        assert_eq!(has(&st, "notion"), Some(Act::Private("notion".into(), chrome.into())));
        assert_eq!(has(&st, chrome), Some(Act::Private(chrome.into(), chrome.into())), "pinned by its path");
        assert_eq!(has(&st, "Chrome._crx_abc"), None, "a site made into an app");
        assert_eq!(has(&st, "steam"), None);
        // One that Windows does not list goes by the window it has.
        let win = |hwnd, exe: &str| smooth_platform::wins::Win { hwnd, title: "x".into(), aumid: "x".into(), exe: exe.into(), pid: 1, minimized: false, monitor: 0 };
        st.wins = vec![win(1, note), win(2, r"D:\Portable\firefox.exe"), win(3, r"C:\Program Files\WindowsApps\Mozilla\firefox.exe")];
        st.tasks = [("a", 1), ("b", 2), ("c", 3)].map(|(id, w)| smooth_core::tasks::Task { id: id.into(), windows: vec![w], ..Default::default() }).into();
        assert_eq!(["a", "b", "c"].map(|id| has(&st, id).is_some()), [false, true, false]);
    }
    #[test]
    fn the_web_stays_in_reach() {
        let _english = crate::render::english();
        let st = state();
        let mut v = results(&st, "report");
        v.extend((0..9).map(|i| file_hit(&smooth_platform::files::Hit { name: format!("report {i}.txt"), path: format!(r"C:\r{i}.txt"), folder: false }, i)));
        sort(&mut v);
        let seen = &v[..crate::views::start::ROWS];
        assert!(seen.iter().any(|h| matches!(&h.act, Act::Url(u) if u.starts_with("https://"))));
        assert!(matches!(seen[0].icon, IconRef::File(_)), "but not in front of what was found");
    }
    #[test]
    fn a_name_that_could_be_an_address_is_a_file_if_there_is_one() {
        let _english = crate::render::english();
        for q in ["main.rs", "photo.ai", "script.pl"] {
            let mut v = results(&state(), q);
            assert!(matches!(&v[0].act, Act::Url(u) if *u == format!("https://{q}")), "there is no better one yet");
            let was = v.clone();
            v.push(file_hit(&smooth_platform::files::Hit { name: q.into(), path: format!(r"C:\{q}"), folder: false }, 0));
            sort(&mut v);
            assert!(matches!(v[0].icon, IconRef::File(_)) && again(&v, &was, 0) == 0, "{q}");
        }
        let v = results(&state(), "example.com");
        assert!(v[0].score == 940 && again(&v, &v, 0) == 0);
    }
    #[test]
    fn a_file_says_what_opens() {
        let _english = crate::render::english();
        let of = |name: &str, folder| file_hit(&smooth_platform::files::Hit { name: name.into(), path: format!(r"C:\a\{name}"), folder }, 0);
        assert_eq!(["a.exe", "a.cmd", "a.lnk", "a.txt"].map(|n| of(n, false).kind), ["Program", "Script", "Shortcut", "File"]);
        let h = of("a\u{202e}txt.exe", true);
        assert_eq!((h.kind, h.title.as_str()), ("Folder", "atxt.exe"));
        assert_eq!(h.act, Act::OpenFile("C:\\a\\a\u{202e}txt.exe".into(), true), "the real name is what is opened");
    }
    /// By its name alone Windows looks for a program in the folder of Smooth and the current one first.
    #[test]
    fn programs_of_windows_are_called_by_their_address() {
        fn walk(dir: &std::path::Path, bad: &mut Vec<String>) {
            for f in std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()) {
                if f.is_dir() {
                    walk(&f, bad);
                } else if f.extension().is_some_and(|e| e == "rs") {
                    let s = std::fs::read_to_string(&f).unwrap();
                    let s = s.split("#[cfg(test)]").next().unwrap();
                    for (at, _) in s.match_indices(".exe\"") {
                        let from = s[..at].rfind('"').unwrap();
                        let before = s[..from].trim_end_matches('&');
                        if !s[from..at].contains(['\\', '{', ' ']) && ["run(", "open(", "Url(", "new(", "=> "].iter().any(|c| before.ends_with(c)) {
                            bad.push(format!("{}: {}", f.display(), &s[from..at]));
                        }
                    }
                }
            }
        }
        let mut bad = vec![];
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        for dir in [here.join("src"), here.join("../platform/src")] {
            walk(&dir, &mut bad);
        }
        assert!(bad.is_empty(), "{bad:?}");
    }
    #[test]
    fn files_stay_in_the_order_they_were_found_in() {
        let _english = crate::render::english();
        let file = |p: &str| smooth_platform::files::Hit { name: p.rsplit('\\').next().unwrap().into(), path: p.into(), folder: false };
        let mut v = results(&state(), "plan");
        // The one from elsewhere has the shortest name.
        let found = [r"C:\Users\Ada\a long name with plan.txt", r"C:\Users\Ada\my plan.txt", r"D:\plan"];
        v.extend(found.iter().enumerate().map(|(i, p)| file_hit(&file(p), i)));
        sort(&mut v);
        let now: Vec<&str> = v.iter().filter_map(|h| if let IconRef::File(p) = &h.icon { Some(p.as_str()) } else { None }).collect();
        assert_eq!(now, found);
    }
    #[test]
    fn the_obvious_answer_comes_first() {
        let _english = crate::render::english();
        let st = state();
        let first = |q: &str| results(&st, q)[0].title.clone();
        assert_eq!(first("notep"), "Notepad");
        assert_eq!(first("2+2*3"), "8");
        assert_eq!(first("timer 10"), "Timer 10m");
        assert_eq!(first("таймер 10"), "Timer 10m");
        assert_eq!(first("таймер 1ч 30м"), "Timer 1h 30m");
        assert_eq!(first("yt lofi beats"), "YouTube: lofi beats");
        assert_eq!(first("rust-lang.org"), "rust-lang.org");
        assert_eq!(first("shut"), "Shut down");
        assert_eq!(first("how tall is the eiffel tower"), "how tall is the eiffel tower");
        assert!(results(&st, "  ").is_empty());
    }
    #[test]
    fn pinning_from_the_results_can_be_taken_back() {
        let _english = crate::render::english();
        let mut st = state();
        st.results = results(&st, "notep");
        let can = |st: &State, on: bool| st.results[0].more.iter().any(|m| matches!(&m.2, Act::StartPin(id, x) if id == "notepad" && *x == on));
        assert!(can(&st, true) && !can(&st, false));
        st.cfg.bar.start_pins = Some(vec!["notepad".into()]);
        pins_changed(&mut st);
        assert!(can(&st, false) && !can(&st, true));
        assert!(st.results.iter().filter(|h| !matches!(h.act, Act::Launch(_))).all(|h| h.more.is_empty()));
    }
    #[test]
    fn an_app_can_be_found_and_removed() {
        let _english = crate::render::english();
        let mut st = state();
        let what = |st: &State, id: &str| with_app(st, id).concat().iter().map(|m| m.1).collect::<Vec<_>>();
        let (at, off) = ("Open file location", "Uninstall…");
        assert!(![at, off].iter().any(|t| what(&st, "notepad").contains(t)));
        (st.apps[0].target, st.apps[0].remove) = (r"C:\Notes\n.exe".into(), Remove::Entry(Default::default()));
        assert!([at, off].iter().all(|t| what(&st, "notepad").contains(t)));
        // Nothing goes without a question.
        assert!(with_app(&st, "notepad")[2].iter().all(|m| matches!(&m.2, Act::Open(What::Menu(Menu::Uninstall(id))) if id == "notepad")));
        (st.apps[1].id, st.apps[1].place) = ("Notion_x!App".into(), r"C:\Apps\Notion".into());
        assert!([at, "App settings"].iter().all(|t| what(&st, "Notion_x!App").contains(t)));
        assert!(what(&st, r"D:\tool.exe").contains(&at));
    }
    #[test]
    fn what_is_chosen_stays_chosen_when_files_arrive() {
        let _english = crate::render::english();
        let of = |t: &str, score| Hit { score, ..hit(t, "", IconRef::File(t.into()), "", Act::Url(t.into()), score) };
        let mut now = vec![of("b", 500), of("a", 400)];
        let was = now.clone();
        now.push(of("c", 900));
        sort(&mut now);
        assert_eq!(again(&now, &was, 1), 2);
        assert_eq!(again(&now, &was, 0), 1, "also the first one, which Enter would open");
        assert_eq!((again(&now[..1], &was, 1), again(&now, &was, 7), again(&now, &[], 0)), (0, 0, 0));
        // Nothing was there but the way to the web, and nobody has chosen it.
        let was = vec![of("web", WEB)];
        let now = [of("report.md", 60), of("web", WEB)];
        assert_eq!(again(&now, &was, 0), 0);
        assert_eq!(again(&now, &now, 1), 1, "here somebody went down to it");
    }
    /// Reads the sources, so that no text of the interface is forgotten.
    #[test]
    fn everything_has_a_translation() {
        fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
            for f in std::fs::read_dir(dir).unwrap().flatten() {
                if f.path().is_dir() {
                    walk(&f.path(), out);
                } else if f.path().extension().is_some_and(|e| e == "rs") {
                    let s = std::fs::read_to_string(f.path()).unwrap();
                    out.extend(s.split("tr(\"").skip(1).filter_map(|t| Some(t[..t.find("\")")?].to_string())));
                }
            }
        }
        let mut all: Vec<String> = PAGES.iter().map(|p| p.0.to_string()).collect();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        all.retain(|t| !t.contains("\").skip"));
        assert!(all.len() > 300);
        let missing: Vec<_> = all.iter().filter(|t| !smooth_core::i18n::known(t)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
    /// The example has to work the way it is written there.
    #[test]
    fn the_day_to_count_down_to_is_understood_in_every_language() {
        let _studio = crate::render::studio_abroad();
        for l in smooth_core::i18n::locales() {
            smooth_core::i18n::set_language(l.code);
            let today = smooth_core::date::Date::new(2026, 5, 14);
            let e = smooth_core::quickadd::parse(tr("Holiday 12 March"), today, today).unwrap();
            assert_eq!((e.title.as_str(), e.day), (tr("Holiday"), smooth_core::date::Date::new(2027, 3, 12)), "{}", l.code);
        }
    }
    #[test]
    fn the_web_is_always_an_option() {
        let _english = crate::render::english();
        assert!(results(&state(), "zzzz").iter().any(|h| matches!(&h.act, Act::Url(u) if u.contains("zzzz"))));
    }
    #[test]
    fn refresh_drops_uninstalled_apps_and_keeps_files() {
        let _english = crate::render::english();
        let mut st = state();
        let mut prev = results(&st, "notep");
        prev.push(file_hit(&smooth_platform::files::Hit { name: "notes.txt".into(), path: r"C:\notes.txt".into(), folder: false }, 0));
        st.apps.retain(|a| a.id != "notepad");
        let after = refresh(&st, "notep", &prev);
        assert!(!after.iter().any(|h| matches!(&h.act, Act::Launch(id) if id == "notepad")));
        assert!(after.iter().any(|h| matches!(&h.icon, IconRef::File(p) if p == r"C:\notes.txt")));
    }
}
