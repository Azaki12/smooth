//! What each piece of glass shows. Views only read the state; clicking returns an `Act`.
pub mod bar;
pub mod board;
pub mod charge;
pub mod clips;
pub mod clock;
pub mod customize;
pub mod debloat;
pub mod folded;
pub mod gadget;
pub mod home;
pub mod manager;
pub mod menu;
pub mod quick;
pub mod settings;
pub mod side;
pub mod snap;
pub mod snippet;
pub mod start;
pub mod startup;
pub mod stickies;
pub mod switcher;
pub mod update;
pub mod welcome;
pub mod widgets;
pub mod words;

use crate::state::*;
use crate::ui::{Ctx, Ui};
use smooth_compose::painter::Shared;
use smooth_core::Rect;

/// Parts of the state. A view is painted again only when one of its parts changed.
pub mod topic {
    pub const CLOCK: u32 = 1;
    pub const MEDIA: u32 = 1 << 1;
    pub const SOUND: u32 = 1 << 2;
    pub const NET: u32 = 1 << 3;
    pub const POWER: u32 = 1 << 4;
    pub const STATS: u32 = 1 << 5;
    pub const APPS: u32 = 1 << 6;
    pub const ICONS: u32 = 1 << 7;
    pub const NOTES: u32 = 1 << 8;
    pub const TRAY: u32 = 1 << 9;
    pub const WEATHER: u32 = 1 << 10;
    pub const AGENDA: u32 = 1 << 11;
    pub const LISTS: u32 = 1 << 12;
    pub const TIMER: u32 = 1 << 13;
    pub const SEARCH: u32 = 1 << 14;
    pub const LIMITS: u32 = 1 << 15;
    pub const GITHUB: u32 = 1 << 16;
    pub const SCREEN: u32 = 1 << 17;
    pub const WALL: u32 = 1 << 18;
    pub const EDIT: u32 = 1 << 19;
    pub const PRIVACY: u32 = 1 << 20;
    pub const PILL: u32 = 1 << 21;
    pub const VIEW: u32 = 1 << 22;
    pub const UPDATE: u32 = 1 << 23;
    pub const PLAYERS: u32 = 1 << 24;
    pub const DESKTOPS: u32 = 1 << 25;
    pub const PICTURE: u32 = 1 << 26;
    pub const ALL: u32 = u32::MAX;
}

/// What a surface is called, for those who cannot see it.
pub fn title(st: &State, w: &What) -> String {
    use smooth_core::i18n::tr;
    match w {
        What::Home => tr("Home").into(),
        What::Start => tr("Start").into(),
        What::Code => tr("Login code").into(),
        What::Clips => tr("Clipboard").into(),
        What::Shot => tr("Screenshot").into(),
        What::Words => tr("Text in the picture").into(),
        What::Snippet(id) => snippet::title(*id).into(),
        What::Snap(_) => String::new(),
        What::Update => tr("New version").into(),
        What::Quick(_) => tr("Quick settings").into(),
        What::Weather => tr("Weather").into(),
        What::Windows(id) | What::Folder(id) => st.app_name(id),
        What::Carried(w) => st.wins.iter().find(|x| x.hwnd == *w).map_or(String::new(), |x| x.title.clone()),
        What::Settings(_) => tr("Settings").into(),
        What::Customize | What::Arrange => tr("Customize the bar").into(),
        What::Welcome(_) => smooth_core::APP.into(),
        What::Switcher => tr("Switch windows").into(),
        What::Menu(Menu::Uninstall(id)) => menu::question(st, id),
        What::Menu(Menu::Sure(d)) => menu::sure(st, *d).0,
        What::Manager(p) => manager::pane(*p).1.into(),
        What::Gadget => tr("Small widget").into(),
        What::Clock => tr("Floating clock").into(),
        What::Board => tr("Floating clipboard").into(),
        What::Stickies => tr("Sticky notes").into(),
        What::Battery => charge::spoken(st),
        What::Menu(_) => tr("Menu").into(),
        What::Tip(t) => t.clone(),
        What::Island(i) | What::Widget(i) => settings::island_name(*i).into(),
    }
}

pub fn topics(w: &What) -> u32 {
    use smooth_core::config::Island as I;
    use topic::*;
    match w {
        What::Island(I::Pill) => PILL | MEDIA | TIMER | NOTES | ICONS | AGENDA | CLOCK | SOUND | LISTS,
        What::Island(I::Status) => CLOCK | NET | SOUND | POWER | WEATHER | PRIVACY,
        What::Island(I::Tray) => TRAY | ICONS,
        What::Island(I::ShowDesktop | I::Search) => 0,
        What::Island(I::Desktops) => DESKTOPS,
        What::Island(I::Profile) => VIEW,
        What::Island(I::Buttons) => APPS | ICONS | VIEW,
        What::Island(I::Apps) | What::Widget(I::Apps) => APPS | ICONS,
        What::Island(I::Memory | I::Cpu | I::Gpu | I::Disk | I::Network) => STATS,
        What::Widget(I::Memory | I::Cpu | I::Gpu | I::Disk | I::Network) => STATS | ICONS,
        What::Island(I::Ai) | What::Widget(I::Ai) => LIMITS | CLOCK,
        What::Island(I::Github) | What::Widget(I::Github) => GITHUB,
        What::Island(I::ScreenTime) | What::Widget(I::ScreenTime) => SCREEN | ICONS | VIEW,
        What::Island(I::Wallpaper) | What::Widget(I::Wallpaper) => WALL | ICONS,
        What::Widget(_) => VIEW,
        What::Home => MEDIA | TIMER | NOTES | ICONS | AGENDA | CLOCK | LISTS | EDIT | VIEW | UPDATE,
        What::Start => SEARCH | ICONS | APPS | EDIT | VIEW,
        What::Code => PILL | VIEW,
        What::Clips | What::Board => LISTS | ICONS | EDIT | VIEW | CLOCK,
        What::Stickies => LISTS | EDIT | VIEW | ICONS,
        What::Shot => PILL | LISTS | ICONS | VIEW,
        What::Words => PICTURE | VIEW,
        What::Snippet(_) => EDIT | VIEW,
        What::Update => UPDATE | VIEW,
        What::Switcher => VIEW | ICONS | EDIT,
        What::Quick(_) => SOUND | NET | POWER | TRAY | ICONS | VIEW | EDIT | TIMER,
        What::Weather => WEATHER,
        What::Windows(_) => APPS | ICONS | PLAYERS | MEDIA,
        What::Carried(_) => APPS | ICONS,
        What::Snap(_) => VIEW,
        What::Folder(_) => APPS | ICONS | EDIT,
        What::Menu(_) | What::Customize | What::Arrange => VIEW,
        What::Tip(_) => 0,
        What::Settings(_) | What::Welcome(_) => VIEW | EDIT | ICONS | UPDATE | POWER,
        What::Gadget => VIEW | EDIT | UPDATE | LIMITS,
        What::Clock => VIEW | CLOCK,
        What::Battery => VIEW | POWER,
        // There is a picture of everything in it.
        What::Manager(_) => VIEW | EDIT | ICONS | UPDATE | STATS | APPS | WALL | CLOCK | POWER | LIMITS,
    }
}

/// What a surface is, in two parts: the panel around the list, and the list in it. The month
/// in Home is in neither: opening it only makes the panel taller, painted in place.
pub struct Key {
    shell: String,
    content: String,
}

/// How much of a surface a change replaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The same list: paint in place.
    InPlace,
    /// The same panel, another list in it: the chrome stays, only the list cross-fades.
    Content,
    /// Another panel: the whole page cross-fades.
    Page,
}

pub fn change(old: &Key, new: &Key) -> Change {
    if old.shell != new.shell {
        Change::Page
    } else if old.content != new.content {
        Change::Content
    } else {
        Change::InPlace
    }
}

pub fn key(st: &State, w: &What) -> Key {
    use smooth_core::config::Island as I;
    let (shell, content) = match w {
        What::Island(I::Pill) => (
            match st.pill() {
                Pill::Media => format!("m{}", st.track.as_ref().map_or("", |t| t.title.as_str())),
                Pill::Shot => format!("s{}", st.shot.map_or(0, |s| s.id)),
                Pill::Toast => st.toast.as_ref().map_or(String::new(), |t| format!("t{}{}", t.note.id, t.note.title)),
                Pill::Call => st.ringing().map_or(String::new(), |c| format!("c{}", c.key)),
                p => format!("{p:?}"),
            },
            String::new(),
        ),
        What::Island(i) => (format!("{i:?}"), String::new()),
        What::Home => ("home".into(), format!("{:?}", st.tab)),
        What::Clips => ("clips".into(), format!("{:?}", st.sort)),
        What::Stickies => (format!("stickies{}{:?}", st.desk.folded, st.desk.notes.tab), format!("{:?}", st.desk.notes.which)),
        What::Board => (format!("board{}", st.desk.folded), format!("{:?}", st.sort)),
        // The results are chrome, not a list, and the panel changes size: a page change.
        What::Start => (format!("start{}", st.draft(Field::Search).is_empty()), String::new()),
        What::Update => (format!("update{:?}", std::mem::discriminant(&st.update.stage)), String::new()),
        What::Settings(_) if settings::searching(st) => ("settings".into(), "found".into()),
        What::Settings(p) => ("settings".into(), format!("{p:?}")),
        What::Manager(p) if settings::searching(st) => (manager::kind(st, *p), "found".into()),
        What::Manager(p) => (manager::kind(st, *p), format!("{p:?}")),
        What::Gadget => (format!("gadget{}", st.desk.folded), format!("{}", settings::searching(st))),
        What::Snap(_) => ("snap".into(), String::new()),
        w => (format!("{w:?}"), String::new()),
    };
    // Everything on the bar looks different while it is being arranged.
    let shell = if st.arranging && matches!(w, What::Island(_)) { shell + " held" } else { shell };
    Key { shell, content }
}

/// Size in units of the interface, before scaling.
pub fn size(st: &State, sh: &Shared, ctx: Ctx, w: &What) -> (f32, f32) {
    match w {
        What::Island(i) => bar::size(st, sh, ctx, *i),
        What::Home => home::size(st, ctx),
        What::Start => start::size(st, ctx),
        What::Code => bar::CODE_SIZE,
        What::Clips => clips::size(ctx),
        What::Shot => clips::shot_size(st),
        What::Words => words::size(st, ctx),
        What::Snippet(_) => snippet::size(ctx),
        What::Update => update::size(st, sh, ctx),
        What::Switcher => switcher::size(st, ctx),
        What::Quick(q) => quick::size(st, ctx, *q),
        What::Widget(_) | What::Weather | What::Windows(_) | What::Folder(_) => widgets::size(st, ctx, w),
        What::Carried(_) => widgets::PREVIEW,
        What::Snap(_) => snap::size(ctx),
        What::Menu(m) => menu::size(st, sh, ctx, m),
        What::Tip(t) => (sh.measure(t, 12.5, 400, None).0.min(420.0).ceil() + 22.0 + if swatch(t).is_some() { 22.0 } else { 0.0 }, 30.0),
        What::Settings(_) => (settings::W.min(ctx.w - 24.0), settings::H.min(ctx.h - 90.0)),
        What::Customize => customize::size(sh, ctx),
        What::Arrange => customize::line_size(sh, ctx),
        What::Welcome(_) => welcome::SIZE,
        What::Manager(_) => (ctx.w, ctx.h),
        What::Gadget => gadget::size(st, sh, ctx),
        What::Clock => clock::size(st, sh),
        What::Battery => charge::size(st, sh),
        What::Board => board::size(st, sh, ctx),
        What::Stickies => stickies::size(st, sh, ctx),
    }
}

/// Whether one simply takes the place of the other, as colours under a moving pointer do.
pub fn flows(a: &What, b: &What) -> bool {
    matches!((a, b), (What::Snap(_), What::Snap(_))) || matches!((a, b), (What::Tip(a), What::Tip(b)) if swatch(a).is_some() && swatch(b).is_some())
}
/// A tip that names a colour shows it too.
fn swatch(t: &str) -> Option<smooth_core::color::Color> {
    t.starts_with('#').then(|| smooth_core::color::Color::parse(t)).flatten()
}

/// Corner radius of the glass.
pub fn radius(st: &State, w: &What, r: Rect) -> f32 {
    let h = r.h;
    match w {
        What::Island(_) => (h.min(r.w) / 2.0).min(24.0),
        What::Menu(_) => 18.0,
        What::Carried(_) => 15.0,
        What::Tip(_) => 11.0,
        What::Manager(_) => 0.0,
        What::Clock => clock::radius(st, h),
        What::Battery => h / 2.0,
        What::Gadget | What::Board | What::Stickies => (h / 2.0).min(24.0).max(if h <= folded::H { h / 2.0 } else { 0.0 }),
        What::Widget(_) | What::Weather | What::Windows(_) | What::Folder(_) | What::Arrange | What::Snap(_) => 24.0,
        _ => 28.0,
    }
}

/// Whether everything on that page is at the other side, as it is where one reads from right to left. Pictures of something real are not.
pub fn turned(w: &What) -> bool {
    smooth_core::i18n::backwards() && !matches!(w, What::Words | What::Snap(_) | What::Clock)
}
fn page(ui: &mut Ui, w: &What, draw: impl FnOnce(&mut Ui, &What)) {
    let was = ui.p.flipped();
    ui.p.flip(turned(w));
    draw(ui, w);
    if turned(w) {
        ui.out.flip(ui.p.size.0);
    }
    ui.p.flip(was);
}
pub fn draw(ui: &mut Ui, w: &What) {
    page(ui, w, chrome);
}
fn chrome(ui: &mut Ui, w: &What) {
    match w {
        What::Island(i) => bar::draw(ui, *i),
        What::Home => home::draw(ui),
        What::Start => start::draw(ui),
        What::Code => bar::code(ui),
        What::Clips => clips::draw(ui),
        What::Shot => clips::shot(ui),
        What::Words => words::draw(ui),
        What::Snippet(id) => snippet::draw(ui, *id),
        What::Snap(on) => snap::draw(ui, *on),
        What::Update => update::draw(ui),
        What::Switcher => switcher::draw(ui),
        What::Quick(q) => quick::draw(ui, *q),
        What::Widget(_) | What::Weather | What::Windows(_) | What::Folder(_) | What::Carried(_) => widgets::draw(ui, w),
        What::Menu(m) => menu::draw(ui, m),
        What::Tip(t) => {
            let mut a = ui.p.area();
            if let Some(c) = swatch(t) {
                a.cut_left(9.0);
                ui.p.fill(a.cut_left(16.0).center(16.0, 16.0), 5.0, c);
            }
            ui.center(t, a.inset(6.0, 0.0), 12.5, 400, ui.c.text)
        }
        What::Settings(p) => settings::draw(ui, *p),
        What::Customize => customize::draw(ui),
        What::Arrange => customize::line(ui),
        What::Welcome(n) => welcome::draw(ui, *n),
        What::Manager(p) => manager::draw(ui, *p),
        What::Gadget => gadget::draw(ui),
        What::Clock => clock::draw(ui),
        What::Battery => charge::draw(ui),
        What::Board => board::draw(ui),
        What::Stickies => stickies::draw(ui),
    }
}

/// The scrolled part, if `draw` declared one. The area is as wide as the window onto it.
pub fn body(ui: &mut Ui, w: &What) {
    page(ui, w, inside);
}
fn inside(ui: &mut Ui, w: &What) {
    match w {
        What::Home => home::body(ui),
        What::Start => start::body(ui),
        What::Clips => clips::body(ui),
        What::Snippet(_) => snippet::body(ui),
        What::Quick(q) => quick::body(ui, *q),
        What::Settings(p) => settings::body(ui, *p),
        What::Update => update::body(ui),
        What::Manager(p) => manager::body(ui, *p),
        What::Gadget => gadget::body(ui),
        What::Board => board::body(ui),
        What::Stickies => stickies::body(ui),
        What::Widget(_) | What::Weather | What::Windows(_) => widgets::body(ui, w),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// What is drawn at the other side is also clicked there.
    #[test]
    fn a_page_read_from_the_right_is_the_other_way_round() {
        let (gfx, _studio) = crate::render::studio_abroad();
        smooth_core::i18n::set_language("ar");
        let mut st = crate::render::demo(true, None, None);
        st.wins.clear();
        let ctx = Ctx { apps: 10, monitor: 0, w: 1920.0, h: 1080.0 };
        for (w, real) in [(What::Quick(Quick::Main), false), (What::Home, false), (What::Settings(Page::Look), false), (What::Clock, true)] {
            let (wide, high) = size(&st, &gfx.shared, ctx, &w);
            let mut two = vec![];
            for page in [chrome as fn(&mut Ui, &What), draw] {
                gfx.offscreen(wide.ceil() as u32, high.ceil() as u32, 1.0, |p| {
                    p.inner(smooth_core::rect(0.0, 0.0, wide, high), |p| {
                        let mut ui = Ui::new(p, &st, ctx);
                        page(&mut ui, &w);
                        two.push(ui.out.spots.iter().map(|s| (s.act.clone(), s.r)).collect::<Vec<_>>());
                    })
                })
                .unwrap();
            }
            assert_eq!(two[0].len(), two[1].len());
            for ((act, a), (_, b)) in two[0].iter().zip(&two[1]) {
                let other = smooth_core::rect(wide - a.right(), a.y, a.w, a.h);
                // The keys of a song stand the same way everywhere.
                let song = matches!(act, Act::Media(c) if *c != smooth_platform::media::Cmd::Other) || matches!(act, Act::Slide(Slide::Seek));
                let there = if real { *a } else { other };
                assert!(song || (there.x - b.x).abs() < 0.5, "{w:?} {act:?}: {a:?} {b:?}");
            }
            let at = |c: smooth_platform::media::Cmd| two[1].iter().find(|s| s.0 == Act::Media(c)).map(|s| s.1.x);
            if w == What::Home {
                assert!(at(smooth_platform::media::Cmd::Prev) < at(smooth_platform::media::Cmd::Next));
            }
        }
        smooth_core::i18n::set_language("en");
    }
    #[test]
    fn only_the_list_changes_under_the_same_chrome() {
        let _english = crate::render::english();
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        let home = key(&st, &What::Home);
        st.tab = Tab::Todo;
        let todo = key(&st, &What::Home);
        assert_eq!(change(&home, &todo), Change::Content);
        st.month = true;
        assert_eq!(change(&todo, &key(&st, &What::Home)), Change::InPlace);
        assert_eq!(change(&key(&st, &What::Settings(Page::General)), &key(&st, &What::Settings(Page::Look))), Change::Content);
        let clips = key(&st, &What::Clips);
        st.sort = smooth_core::stash::Sort::Pictures;
        assert_eq!(change(&clips, &key(&st, &What::Clips)), Change::Content);
        assert_eq!(change(&key(&st, &What::Quick(Quick::Main)), &key(&st, &What::Quick(Quick::Wifi))), Change::Page);
        assert_eq!(change(&key(&st, &What::Welcome(0)), &key(&st, &What::Welcome(1))), Change::Page);
        assert_eq!(change(&home, &key(&st, &What::Settings(Page::General))), Change::Page);
    }
}
