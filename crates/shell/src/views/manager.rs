//! The window to manage Smooth from: looking after it, all the settings, and a picture of what they do.
use super::settings::{self, island_name, list, searching, tall, List};
use super::{bar, update};
use crate::state::*;
use crate::ui::*;
use crate::{kept, layout, render, views};
use smooth_core::color::{rgb, Color};
use smooth_core::config::{Edge, Island};
use smooth_core::date::{minutes, Date};
use smooth_core::i18n::{listed, long_date, plural, tr};
use smooth_core::release::Version;
use smooth_core::{rect, Rect};
use smooth_platform::util::to_local;

/// The least room it needs, and what it takes the first time.
pub const MIN: (f32, f32) = (880.0, 560.0);
pub const SIZE: (f32, f32) = (1000.0, 740.0);
const NAV: f32 = 216.0;
const FOOT: f32 = 46.0;

pub fn pane(p: Pane) -> (char, &'static str) {
    match p {
        Pane::Overview => (g::HOME, tr("Overview")),
        Pane::Backup => (g::SAVE, tr("Backup and data")),
        Pane::Updates => (g::DOWNLOAD, tr("Updates")),
        Pane::Fix => (g::REPAIR, tr("Fix a problem")),
        Pane::Set(p) => settings::page(p),
    }
}
/// The page about an island in the picture.
pub fn leads(i: Island) -> Pane {
    Pane::Set(match i {
        Island::Status => Page::General,
        Island::Pill => Page::Home,
        Island::Apps => Page::Apps,
        Island::Ai => Page::Ai,
        Island::Github => Page::Feeds,
        _ => Page::Bar,
    })
}
/// Something of that page can be seen in the picture.
pub fn pictured(p: Pane) -> bool {
    matches!(p, Pane::Overview | Pane::Set(Page::General | Page::Look | Page::Bar | Page::Apps | Page::Home | Page::Alerts | Page::Ai))
}
/// How tall the picture is there, in a window of that height.
fn picture_height(st: &State, p: Pane, h: f32) -> Option<f32> {
    let most = if p == Pane::Set(Page::Home) { 330.0 } else { 196.0 };
    (pictured(p) && !searching(st) && !st.desk.no_picture && st.model.is_some()).then_some((h * 0.42).min(most))
}
/// Pages with the picture and those without are laid out differently.
pub fn kind(st: &State, p: Pane) -> String {
    format!("manager{:?}", picture_height(st, p, 1000.0))
}

pub fn draw(ui: &mut Ui, p: Pane) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    let side = a.cut_left(NAV);
    ui.p.fill(side, 0.0, c.card);
    ui.p.fill(rect(side.right() - 1.0, side.y, 1.0, side.h), 0.0, c.line);
    let mut nav = side.inset(12.0, 12.0);
    foot(ui, nav.cut_bottom(FOOT));
    nav.cut_bottom(8.0);
    settings::search(ui, nav.cut_top(34.0));
    nav.cut_top(6.0);
    let hunt = searching(st);
    const HEAD: f32 = 26.0;
    let n = Pane::listed().count() as f32;
    let row = ((nav.h - HEAD) / n).min(36.0);
    for x in Pane::listed() {
        if x == Pane::Set(Page::General) {
            let r = nav.cut_top(HEAD);
            ui.text(tr("Settings"), rect(r.x + 11.0, r.y + 6.0, r.w - 11.0, r.h - 6.0), 12.0, 600, c.faint);
        }
        let r = nav.cut_top(row).inset(0.0, 1.0);
        let on = x == p.from() && !hunt;
        let (gl, name) = pane(x);
        if on {
            ui.out.ring = Some((r, 11.0));
        }
        ui.spot(r, name, 11.0, Act::Open(What::Manager(x))).role = Role::Radio(on);
        let mut q = r.inset(11.0, 0.0);
        ui.p.icon(gl, q.cut_left(18.0), 15.0, if on { c.accent } else { c.dim });
        q.cut_left(11.0);
        ui.text(name, q, 13.0, if on { 600 } else { 400 }, c.text);
        if x == Pane::Updates && st.update.newer().is_some() {
            ui.p.circle(r.right() - 14.0, r.cy(), 3.5, c.accent);
        }
    }

    let tall_as = a.h;
    let mut a = a.inset(26.0, 14.0);
    let mut head = a.cut_top(42.0);
    if pictured(p) && !hunt {
        let label = if st.desk.no_picture { tr("Show the picture") } else { tr("Hide the picture") };
        let w = ui.p.measure(label, 13.0, 600) + 44.0;
        ui.button(head.cut_right(w).center(w, 32.0), Some(g::PICTURE), label, Kind::Quiet, Act::Picture(st.desk.no_picture));
    }
    ui.text(if hunt { tr("Search") } else { pane(p).1 }, head, 20.0, 600, c.text);
    a.cut_top(6.0);
    if let Some(h) = picture_height(st, p, tall_as) {
        picture(ui, a.cut_top(h), p);
        a.cut_top(4.0);
    }
    if let Some((title, body, _)) = &st.desk.notice {
        let r = a.cut_bottom(notice_tall(ui, a.w, title, body));
        notice(ui, r, title, body);
        a.cut_bottom(8.0);
    }
    let h = tall(ui, a.w, |l| shown(l, p));
    ui.out.body = Some((a, h + 12.0));
}

/// A word about what was just done, in as many lines as it needs.
pub fn notice(ui: &Ui, r: Rect, title: &str, body: &str) {
    let c = ui.c;
    ui.p.fill(r, 14.0, c.accent.alpha(0.18));
    let q = r.inset(16.0, 0.0);
    let (first, second) = notice_lines(ui, q.w, title, body);
    let y = q.cy() - (first + second) / 2.0;
    ui.lines(title, rect(q.x, y, q.w, first), 13.0, 600, c.text);
    if second > 0.0 {
        ui.para(body, rect(q.x, y + first + 2.0, q.w, second - 2.0), 12.0, c.dim);
    }
}
fn notice_lines(ui: &Ui, w: f32, title: &str, body: &str) -> (f32, f32) {
    (ui.p.height(title, 13.0, 600, w).ceil(), if body.is_empty() { 0.0 } else { ui.p.height(body, 12.0, 400, w).ceil() + 2.0 })
}
pub fn notice_tall(ui: &Ui, w: f32, title: &str, body: &str) -> f32 {
    let (first, second) = notice_lines(ui, w - 32.0, title, body);
    (first + second + 18.0).max(if body.is_empty() { 40.0 } else { 56.0 })
}

pub fn body(ui: &mut Ui, p: Pane) {
    list(ui, |l| shown(l, p));
}
/// The rows of a page, or what was looked for on any of them.
fn shown(l: &mut List, p: Pane) {
    if searching(l.ui.st) {
        settings::found(l, all);
    } else {
        rows(l, p);
    }
}
/// The rows of all pages, for a search.
pub fn all(l: &mut List) {
    for p in Pane::all() {
        l.about(pane(p).1, Act::Open(What::Manager(p)));
        rows(l, p);
    }
}

/// Whether it runs, and the way to change that. Always in sight.
fn foot(ui: &mut Ui, r: Rect) {
    let (c, d) = (ui.c, &ui.st.desk);
    ui.p.fill(r, 14.0, c.card);
    let mut q = r.inset(12.0, 0.0);
    ui.p.circle(q.x + 4.0, q.cy(), 4.0, if d.running { c.good } else { c.warn });
    q.cut_left(18.0);
    if d.busy.is_some() {
        return ui.text(tr("One moment…"), q, 13.0, 600, c.dim);
    }
    if d.running {
        for (gl, label, act) in [(g::STOP, tr("Stop"), Deed::Stop), (g::RESTART, tr("Restart"), Deed::Restart)] {
            ui.icon_button(q.cut_right(32.0).center(30.0, 30.0), gl, label, Act::Deed(act)).tip = Some(label.into());
        }
    } else {
        let label = tr("Start");
        let w = (ui.p.measure(label, 13.0, 600) + 44.0).min(110.0);
        ui.button(q.cut_right(w).center(w, 30.0), Some(g::PLAY), label, Kind::Primary, Act::Deed(Deed::Start));
        q.cut_right(6.0);
    }
    ui.text(if d.running { tr("Running") } else { tr("Stopped") }, q, 13.0, 600, c.text);
}

/// The screen as it would look with these settings, in small. What is shown on it is made up, apart from the apps.
fn picture(ui: &mut Ui, r: Rect, page: Pane) {
    let (st, c) = (ui.st, ui.c);
    let Some(m) = st.model.as_deref() else { return };
    m.icons.borrow_mut().clone_from(&st.icons.borrow());
    match &m.wallpaper {
        Some(b) => ui.p.image(b, r, 16.0, 1.0),
        None => ui.p.fill_gradient(r, 16.0, &[(0.0, rgb(0x3a4a7a)), (1.0, rgb(0xb0688c))], true),
    }
    // Two windows, so that it looks like a desktop.
    let desk = match m.cfg.bar.edge {
        Edge::Bottom => rect(r.x, r.y, r.w, r.h - 34.0),
        Edge::Top => rect(r.x, r.y + 34.0, r.w, r.h - 34.0),
        Edge::Left => rect(r.x + 34.0, r.y, r.w - 34.0, r.h),
        Edge::Right => rect(r.x, r.y, r.w - 34.0, r.h),
    };
    for (x, y, w, h) in [(0.09, 0.2, 0.44, 0.68), (0.44, 0.31, 0.42, 0.6)] {
        let q = rect(desk.x + desk.w * x, desk.y + desk.h * y, desk.w * w, desk.h * h);
        ui.p.fill(q, 7.0, Color::WHITE.alpha(0.16));
        ui.p.fill(rect(q.x + 8.0, q.y + 7.0, q.w - 16.0, 4.0), 2.0, Color::WHITE.alpha(0.22));
    }
    if st.desk.running {
        bar_in(ui, m, r, page);
    } else {
        // What there is without Smooth.
        let t = rect(r.x, r.bottom() - 28.0, r.w, 28.0);
        let (back, ink) = if st.look.dark { (rgb(0x202020), Color::WHITE) } else { (rgb(0xe9ebf2), rgb(0x1a1a1a)) };
        ui.p.fill(t, 16.0, back);
        ui.p.fill(rect(t.x, t.y, t.w, 14.0), 0.0, back);
        let ids: Vec<_> = m.tasks.iter().take(10).map(|t| t.id.clone()).collect();
        let mut x = t.cx() - ids.len() as f32 * 13.0;
        for id in ids {
            let q = rect(x, t.y, 26.0, t.h).center(16.0, 16.0);
            match m.icon(&id) {
                Some(b) => ui.p.image_fit(&b, q, 1.0),
                None => ui.p.fill(q, 4.0, c.accent),
            }
            x += 26.0;
        }
        ui.right(&m.clock(minutes(st.now)), t.inset(14.0, 0.0), 11.0, 400, ink);
    }
    st.wanted.borrow_mut().extend(m.wanted.borrow_mut().drain());
}
/// It is put together as on a screen, where everything is at its real place.
fn bar_in(ui: &mut Ui, m: &State, r: Rect, page: Pane) {
    ui.fixed(r, |ui| screen_in(ui, m, ui.p.area(), page));
}
fn screen_in(ui: &mut Ui, m: &State, r: Rect, page: Pane) {
    let c = ui.c;
    let sh = ui.p.shared();
    let mut ctx = Ctx { apps: 10, monitor: m.main, w: ui.st.desk.width.max(r.w), h: 1080.0 };
    // Only as much of the screen as the bar needs, or nobody could read it.
    let upright = m.cfg.bar.edge.upright();
    let gap = m.cfg.bar.gap;
    let row = layout::islands(m, sh, &mut ctx, None);
    // Who stands over another one takes no room of its own.
    let wide = |i: &[(Island, Rect)]| i.iter().filter(|i| i.0 != Island::ShowDesktop).map(|i| gap + if upright { i.1.h } else { i.1.w }).fold(0.0, f32::max);
    let long = if m.cfg.bar.by_rows() {
        let one = |n: usize| row.chunks(1).filter(|i| m.cfg.bar.level(i[0].0) == n).map(wide).sum::<f32>();
        (0..m.cfg.bar.rows()).map(one).fold(0.0, f32::max)
    } else {
        row.chunk_by(|a, b| m.cfg.bar.column(a.0).contains(&b.0)).map(wide).sum::<f32>()
    };
    let corner = if m.cfg.bar.order.contains(&Island::ShowDesktop) { 2.0 * (bar::H + gap) } else { 0.0 };
    let long = long + corner + 2.0 * layout::MARGIN + 40.0;
    let k = if upright { r.h / long.max(r.h / 0.85) } else { r.w / long.max(r.w / 0.85) };
    (ctx.w, ctx.h) = (r.w / k, r.h / k);
    let all = layout::islands(m, sh, &mut ctx, None);
    ui.p.shrunk(r, k, |p| {
        for (i, q) in &all {
            let what = What::Island(*i);
            render::glass(p, m, *q, views::radius(m, &what, *q));
            render::view(p, m, ctx, &what, *q);
        }
    });
    let place = |q: Rect| rect(r.x + q.x * k, r.y + q.y * k, q.w * k, q.h * k);
    for (i, q) in &all {
        let q = place(*q);
        if leads(*i) == page {
            ui.p.stroke(q.inset(-2.5, -2.5), q.h / 2.0 + 2.5, 2.0, c.accent);
        }
        let s = ui.spot(q, island_name(*i), q.h / 2.0, Act::Open(What::Manager(leads(*i))));
        s.tip = Some(island_name(*i).into());
    }
    let Some(pill) = all.iter().find(|i| i.0 == Island::Pill).map(|i| place(i.1)).filter(|_| page == Pane::Set(Page::Home)) else { return };
    // The panel the page is about, over what opens it.
    let ctx = Ctx { w: 1920.0, h: 1080.0, ..ctx };
    let s = views::size(m, sh, ctx, &What::Home);
    let room = match m.cfg.bar.edge {
        Edge::Bottom => (r.w, pill.y - r.y),
        Edge::Top => (r.w, r.bottom() - pill.bottom()),
        Edge::Left => (r.right() - pill.right(), r.h),
        Edge::Right => (pill.x - r.x, r.h),
    };
    let k = ((room.0 - 16.0) / s.0).min((room.1 - 16.0) / s.1).min(k);
    let (w, h) = (s.0 * k, s.1 * k);
    let x = (pill.cx() - w / 2.0).clamp(r.x + 8.0, r.right() - 8.0 - w);
    let y = (pill.cy() - h / 2.0).clamp(r.y + 8.0, r.bottom() - 8.0 - h);
    let at = match m.cfg.bar.edge {
        Edge::Bottom => (x, pill.y - 8.0 - h),
        Edge::Top => (x, pill.bottom() + 8.0),
        Edge::Left => (pill.right() + 8.0, y),
        Edge::Right => (pill.x - 8.0 - w, y),
    };
    ui.p.shrunk(rect(at.0, at.1, w, h), k, |p| {
        let a = p.area();
        render::glass(p, m, a, views::radius(m, &What::Home, a));
        render::view(p, m, ctx, &What::Home, a);
    });
}

/// `09:12`, or the day if it was another one.
fn when(st: &State, t: i64) -> String {
    let clock = st.clock(minutes(t));
    if Date::of(t) == st.today() {
        clock
    } else {
        listed(&long_date(Date::of(t)), &clock)
    }
}
/// The report about the last time it ended by itself, short enough to look at.
fn excerpt(t: &str) -> String {
    let mut s: String = t.lines().take(8).collect::<Vec<_>>().join("\n");
    if let Some((at, _)) = s.char_indices().nth(700) {
        s.truncate(at);
    }
    s.trim_end().into()
}

fn version(l: &mut List) {
    let st = l.ui.st;
    let u = &st.update;
    let title = format!("{} {}", smooth_core::APP, Version::own());
    let looked = || u.looked.map_or(String::new(), |t| format!(" · {}", tr("looked at {}").replace("{}", &st.clock(minutes(t)))));
    match (&u.stage, u.newer()) {
        (Stage::Fetching(v), _) => drop(l.row(&title, &format!("{} · {}", tr("Fetching the new version"), smooth_core::i18n::percent((v * 100.0) as u32)), 0.0)),
        (Stage::Ready, _) => drop(l.row(&title, tr("Starting it"), 0.0)),
        (Stage::Failed(e), Some(_)) => l.buttons(&title, e, &[(tr("Try again"), Kind::Primary, Act::Update)]),
        (Stage::Failed(e), None) => l.button(&title, e, tr("Look again"), Act::LookForUpdate),
        (_, Some(r)) => l.buttons(&title, &tr("Smooth {} is here").replace("{}", &r.version.to_string()), &[(tr("Update now"), Kind::Primary, Act::Update)]),
        (Stage::Looking, _) => drop(l.row(&title, tr("Looking for a new version…"), 0.0)),
        _ if u.looked.is_some() => l.button(&title, &format!("{}{}", tr("This is the newest version"), looked()), tr("Look again"), Act::LookForUpdate),
        _ => l.button(&title, "", tr("Look for a new one"), Act::LookForUpdate),
    }
}
fn backup(l: &mut List) {
    l.button(tr("Back up settings"), tr("Saves a file you can read and take along"), tr("Save a file"), Act::Deed(Deed::Backup));
}
fn taskbar(l: &mut List) {
    l.button(tr("Bring my taskbar back"), tr("Shows the Windows taskbar again and stops Smooth"), tr("Bring it back"), Act::Deed(Deed::TaskbarBack));
}
/// Something that asks before it does what it says.
fn sure(l: &mut List, title: &str, sub: &str, label: &str, d: Deed) {
    let kind = if d == Deed::Clear(kept::Kind::All) { Kind::Bad } else { Kind::Normal };
    l.buttons(title, sub, &[(label, kind, Act::Open(What::Menu(Menu::Sure(d))))]);
}
pub fn rows(l: &mut List, p: Pane) {
    use kept::Kind as K;
    let st = l.ui.st;
    let (d, t) = (&st.desk, &st.desk.things);
    match p {
        Pane::Overview => {
            l.section(smooth_core::APP);
            if d.busy.is_some() {
                l.row(tr("One moment…"), "", 0.0);
            } else if d.running {
                let since = d.since.map_or(String::new(), |t| tr("Since {}").replace("{}", &when(st, t)));
                let sub = format!("{since}{}{} {}", if since.is_empty() { "" } else { " · " }, tr("Version"), Version::own());
                let title = if d.trial { tr("Smooth is running beside the taskbar") } else { tr("Smooth is running") };
                l.buttons(title, &sub, &[(tr("Restart"), Kind::Normal, Act::Deed(Deed::Restart)), (tr("Stop"), Kind::Normal, Act::Deed(Deed::Stop))]);
            } else {
                l.buttons(tr("Smooth is stopped"), tr("You have the Windows taskbar"), &[(tr("Start"), Kind::Primary, Act::Deed(Deed::Start))]);
            }
            if let Some((at, _)) = &t.crash {
                l.button(&tr("Smooth ended by itself: {}").replace("{}", &when(st, to_local(*at))), "", tr("See the report"), Act::Open(What::Manager(Pane::Fix)));
            }
            l.switch(tr("Start with Windows"), "", st.autostart, Act::Autostart(!st.autostart));
            let on = settings::afloat(st);
            let on = on.iter().skip(1).fold(on.first().map_or(tr("None of them is shown").to_string(), |x| x.to_string()), |a, b| listed(&a, b));
            l.button(tr("Floating windows"), &on, tr("Manage"), Act::Open(What::Manager(Pane::Set(Page::Floating))));
            l.section(tr("Looking after it"));
            version(l);
            backup(l);
            taskbar(l);
        }
        Pane::Backup => {
            l.section(tr("Settings"));
            backup(l);
            sure(l, tr("Restore settings"), tr("From a file you saved earlier"), tr("Choose a file"), Deed::Restore);
            sure(l, tr("Reset settings"), tr("Back to how Smooth came. Your lists stay"), tr("Reset"), Deed::Reset);
            l.section(tr("Sticky notes"));
            l.button(tr("Save all notes as a file"), tr("To read them, or to take them to another computer. Without the locked ones"), tr("Save a file"), Act::Deed(Deed::NotesOut));
            l.button(tr("Bring in notes from a file"), tr("They are added to those that are here"), tr("Choose a file"), Act::Deed(Deed::NotesIn));
            l.section(tr("What Smooth remembers"));
            let two = |a: String, b: String| listed(&a, &b);
            let clips = two(plural(t.clips as u64, "text or file", "texts and files"), plural(t.pictures as u64, "picture", "pictures"));
            let clips = if t.clips + t.pictures > 0 { clips } else { tr("Nothing yet").into() };
            sure(l, tr("Clipboard list"), &clips, tr("Delete"), Deed::Clear(K::Clips));
            let lists = two(plural(t.todos as u64, "to-do", "to-dos"), plural(t.events as u64, "event", "events"));
            let lists = if t.todos + t.events > 0 { lists } else { tr("Nothing yet").into() };
            sure(l, tr("To-dos and events"), &lists, tr("Delete"), Deed::Clear(K::Lists));
            let since = t.since.map_or(tr("Nothing yet").to_string(), |d| tr("Since {}").replace("{}", &long_date(d)));
            sure(l, tr("Screen time"), &since, tr("Delete"), Deed::Clear(K::Screen));
            sure(l, tr("Everything"), tr("Settings and all lists"), tr("Clear everything"), Deed::Clear(K::All));
            l.note(tr("All of it is encrypted and stays on this computer. A file you save yourself is not encrypted, so that you can read it."));
        }
        Pane::Updates => {
            l.section(tr("Version"));
            version(l);
            let on = st.cfg.general.updates;
            l.toggle(tr("Look for new versions"), tr("Asks GitHub a few times a day; nothing is installed by itself"), on, |c| c.general.updates ^= true);
            match d.before {
                Some(v) => sure(l, tr("Go back to the version before"), &tr("{} is still on this computer").replace("{}", &v.to_string()), tr("Go back"), Deed::GoBack),
                None => drop(l.row(tr("Go back to the version before"), tr("There is none on this computer yet"), 0.0)),
            }
            if let Some(r) = &st.update.release {
                l.section(&tr("What is new in {}").replace("{}", &r.version.to_string()));
                update::notes(l, r);
                l.button(tr("All changes"), "", tr("Open"), Act::Url(r.page.clone()));
            }
        }
        Pane::Fix => {
            l.section(tr("Quick help"));
            taskbar(l);
            let again = tr("Your timer keeps running");
            l.button(tr("Restart Smooth"), if d.running { again } else { tr("It is stopped, so this only starts it") }, tr("Restart"), Act::Deed(Deed::Restart));
            l.button(tr("Start beside the taskbar"), tr("To try things without replacing anything"), tr("Start a trial"), Act::Deed(Deed::Trial));
            l.section(tr("Last crash"));
            match &t.crash {
                Some((at, text)) => {
                    l.button(&tr("Smooth ended by itself: {}").replace("{}", &when(st, to_local(*at))), tr("Nothing is sent unless you send it"), tr("Copy the report"), Act::Deed(Deed::CopyReport));
                    l.note(&excerpt(text));
                }
                None => drop(l.row(tr("Smooth has never ended by itself"), "", 0.0)),
            }
        }
        Pane::Set(p) => settings::rows(l, p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{stage_desk, studio, studio_abroad};
    use smooth_core::i18n;

    fn state() -> State {
        let mut st = render::demo(true, None, None);
        stage_desk(&mut st);
        st
    }
    /// What such a page declares: around the list, and in it.
    fn seen(gfx: &smooth_compose::Gfx, st: &State, p: Pane, size: (f32, f32)) -> (Out, Out) {
        let ctx = Ctx { apps: 10, monitor: 1, w: size.0, h: size.1 };
        let (mut out, mut inner) = (Out::default(), Out::default());
        gfx.offscreen(size.0 as u32, size.1 as u32, 1.0, |q| {
            let mut ui = Ui::new(q, st, ctx);
            draw(&mut ui, p);
            out = ui.out;
            if let Some((r, h)) = out.body {
                q.inner(rect(r.x, r.y, r.w, h), |q| {
                    let mut ui = Ui::new(q, st, ctx);
                    body(&mut ui, p);
                    inner = ui.out;
                });
            }
        })
        .unwrap();
        (out, inner)
    }
    fn deeds(o: &Out) -> Vec<Deed> {
        o.spots.iter().filter_map(|s| if let Act::Deed(d) = s.act { Some(d) } else { None }).collect()
    }

    #[test]
    fn whatever_takes_a_moment_says_so_on_every_page() {
        let (gfx, _queue) = studio_abroad();
        let mut st = state();
        st.desk.busy = Some(Deed::Restart);
        for l in i18n::locales() {
            i18n::set_language(l.code);
            gfx.shared.cut();
            let (out, _) = seen(&gfx, &st, Pane::Fix, MIN);
            assert!(deeds(&out).is_empty(), "nothing to press meanwhile");
            assert!(gfx.shared.cut().is_empty(), "{}", l.code);
        }
    }
    #[test]
    fn a_long_notice_is_not_cut_off() {
        let (gfx, _queue) = studio_abroad();
        let mut st = state();
        for l in i18n::locales() {
            i18n::set_language(l.code);
            let long = format!("smooth.toml. {}", tr("It holds private addresses, such as those of your calendars. Share it with care"));
            for (title, body) in
                [(tr("Restored, except for what could not be read"), "look.theme, look.tint, bar.edge, bar.order, …"), (tr("Your settings are saved"), long.as_str()), (tr("Cleared"), "")]
            {
                st.desk.notice = Some((title.into(), body.into(), std::time::Instant::now()));
                gfx.shared.cut();
                let (out, _) = seen(&gfx, &st, Pane::Backup, MIN);
                assert!(gfx.shared.cut().is_empty() && out.body.unwrap().0.h > 150.0, "{}: {title}", l.code);
            }
        }
    }
    #[test]
    fn every_page_has_a_number_of_its_own() {
        let _english = crate::render::english();
        let all: Vec<Pane> = Pane::all().collect();
        assert_eq!((all.len(), Pane::listed().count()), (19, 18));
        for p in &all {
            assert_eq!(Pane::of(p.number()), *p);
        }
        assert_eq!(Pane::of(99), Pane::Overview);
        assert_eq!(Pane::page(Page::About), Pane::Updates);
    }
    #[test]
    fn everything_fits_in_the_smallest_window_in_every_language() {
        let (gfx, _queue) = studio_abroad();
        let mut st = state();
        st.update = Default::default();
        for l in i18n::locales() {
            i18n::set_language(l.code);
            for running in [true, false] {
                st.desk.running = running;
                for p in Pane::all() {
                    gfx.shared.cut();
                    let (out, inner) = seen(&gfx, &st, p, MIN);
                    let (a, h) = out.body.unwrap();
                    assert!(a.h > 150.0, "{p:?}: room for the list: {a:?}");
                    assert!(h > 50.0, "{p:?}");
                    for s in &out.spots {
                        assert!(s.r.x >= 0.0 && s.r.right() <= MIN.0 && s.r.y >= 0.0 && s.r.bottom() <= MIN.1, "{p:?} {}: {:?}", s.label, s.r);
                    }
                    let side: Vec<_> = out.spots.iter().filter(|s| s.r.right() <= NAV).collect();
                    for (i, x) in side.iter().enumerate() {
                        for y in &side[i + 1..] {
                            let apart = x.r.bottom() <= y.r.y + 0.01 || y.r.bottom() <= x.r.y + 0.01 || x.r.right() <= y.r.x + 0.01 || y.r.right() <= x.r.x + 0.01;
                            assert!(apart, "{} and {}", x.label, y.label);
                        }
                    }
                    for s in &inner.spots {
                        assert!(s.r.x >= 0.0 && s.r.right() <= a.w + 0.01, "{p:?} {}: {:?}", s.label, s.r);
                    }
                }
            }
        }
    }
    #[test]
    fn a_search_lists_what_was_found_under_its_page() {
        let (gfx, _queue) = studio_abroad();
        let mut st = state();
        let find = |st: &mut State, t: &str| drop(st.drafts.insert(Field::Find, smooth_core::edit::TextBox::new(t)));
        for l in i18n::locales() {
            i18n::set_language(l.code);
            find(&mut st, tr("App icon size"));
            gfx.shared.cut();
            for size in [MIN, SIZE] {
                let (out, inner) = seen(&gfx, &st, Pane::Overview, size);
                assert!(out.ring.is_none(), "none of the pages is open");
                let (a, h) = out.body.unwrap();
                assert!(h > 60.0 && gfx.shared.cut().is_empty(), "{}", l.code);
                let at = |f: &dyn Fn(&Act) -> bool| inner.spots.iter().find(|s| f(&s.act)).unwrap_or_else(|| panic!("{}", l.code)).r;
                let (page, size) = (at(&|a| *a == Act::Open(What::Manager(Pane::Set(Page::Apps)))), at(&|a| matches!(a, Act::Slide(Slide::IconSize))));
                assert!(page.bottom() <= size.y && inner.spots.iter().all(|s| s.r.right() <= a.w + 0.01));
            }
        }
        i18n::set_language("en");
        // Actions are found too, and nothing that was not looked for is there.
        find(&mut st, "restore");
        let (_, inner) = seen(&gfx, &st, Pane::Set(Page::Look), SIZE);
        assert!(inner.spots.iter().any(|s| s.act == Act::Open(What::Menu(Menu::Sure(Deed::Restore)))));
        assert!(!inner.spots.iter().any(|s| matches!(s.act, Act::Slide(_))));
        find(&mut st, "xyzzy");
        let (out, inner) = seen(&gfx, &st, Pane::Overview, SIZE);
        assert!(inner.spots.is_empty() && out.body.unwrap().1 > 20.0, "it says that there is nothing");
        find(&mut st, "  ");
        assert!(seen(&gfx, &st, Pane::Overview, SIZE).0.ring.is_some(), "a space is no search");
    }
    #[test]
    fn parts_of_the_bar_lead_to_their_page() {
        let (gfx, _queue) = studio();
        let st = state();
        let out = seen(&gfx, &st, Pane::Overview, SIZE).0;
        let shown: Vec<_> = out.spots.iter().filter(|s| s.tip.is_some() && s.r.x > NAV).collect();
        for i in &st.cfg.bar.order {
            let s = shown.iter().find(|s| s.label == island_name(*i)).unwrap_or_else(|| panic!("{i:?} is not in the picture"));
            assert_eq!(s.act, Act::Open(What::Manager(leads(*i))));
        }
        assert_eq!(
            [Island::Status, Island::Pill, Island::Apps, Island::Ai, Island::Cpu, Island::Disk].map(leads),
            [Page::General, Page::Home, Page::Apps, Page::Ai, Page::Bar, Page::Bar].map(Pane::Set)
        );
        // Without Smooth there is nothing of it on the screen, and without the picture nothing at all.
        for change in [(|st: &mut State| st.desk.running = false) as fn(&mut State), |st| st.desk.no_picture = true] {
            let mut st = state();
            change(&mut st);
            assert!(!seen(&gfx, &st, Pane::Overview, SIZE).0.spots.iter().any(|s| s.label == island_name(Island::Cpu)));
        }
    }
    #[test]
    fn what_cannot_be_undone_goes_through_a_question() {
        let (gfx, _queue) = studio();
        let st = state();
        let mut asked = vec![];
        for p in Pane::all() {
            let (out, inner) = seen(&gfx, &st, p, SIZE);
            for d in deeds(&out).into_iter().chain(deeds(&inner)) {
                assert!(!d.asks(), "{p:?}: {d:?} happens at once");
            }
            asked.extend(inner.spots.iter().filter_map(|s| if let Act::Open(What::Menu(Menu::Sure(d))) = s.act { Some(d) } else { None }));
        }
        use kept::Kind::*;
        for d in [Deed::Restore, Deed::Reset, Deed::GoBack, Deed::Clear(Clips), Deed::Clear(Lists), Deed::Clear(Screen), Deed::Clear(All)] {
            assert_eq!(asked.iter().filter(|a| **a == d).count(), 1, "{d:?}");
        }
    }
    #[test]
    fn it_can_be_started_when_it_is_stopped_and_only_then() {
        let (gfx, _queue) = studio();
        let mut st = state();
        for running in [true, false] {
            st.desk.running = running;
            for p in Pane::all() {
                let d = deeds(&seen(&gfx, &st, p, MIN).0);
                assert_eq!((d.contains(&Deed::Start), d.contains(&Deed::Stop)), (!running, running), "{p:?}");
            }
        }
    }
    #[test]
    fn everything_that_floats_is_on_one_page() {
        let (gfx, _queue) = studio();
        let mut st = state();
        let page = Pane::Set(Page::Floating);
        let labels = |st: &State, p| seen(&gfx, st, p, (SIZE.0, 3000.0)).1.spots.iter().map(|s| s.label.clone()).collect::<Vec<_>>();
        let each = ["Show the small widget", "Show the floating clock", "Show the floating clipboard", "Show the sticky notes", "Show the battery"].map(tr);
        // The clock has its switch where its looks are chosen, too.
        for p in Pane::all().filter(|p| *p != Pane::Set(Page::Clock)) {
            let there = labels(&st, p);
            assert!(each.iter().all(|x| there.iter().any(|l| l == x) == (p == page)), "{p:?}: {there:?}");
        }
        // The page of the clock is behind it, and the way back too.
        for (p, to) in [(page, Page::Clock), (Pane::Set(Page::Clock), Page::Floating)] {
            assert!(seen(&gfx, &st, p, (SIZE.0, 3000.0)).1.spots.iter().any(|s| s.act == Act::Open(What::Settings(to))));
            assert!(seen(&gfx, &st, p, SIZE).0.spots.iter().any(|s| s.act == Act::Open(What::Manager(page)) && s.role == Role::Radio(true)));
        }
        (st.cfg.clock.show, st.cfg.battery.show) = (true, true);
        assert!(settings::afloat(&st).ends_with(&[tr("Floating clock"), tr("Battery")]));
        // A computer without one has nothing to choose there.
        st.battery = None;
        assert!(!labels(&st, page).iter().any(|l| l == each[4]) && settings::afloat(&st).last() == Some(&tr("Floating clock")));
    }
    #[test]
    fn the_apps_have_a_page_of_their_own() {
        let (gfx, _queue) = studio();
        let st = state();
        let has = |p| seen(&gfx, &st, Pane::Set(p), SIZE).1.spots.iter().any(|s| matches!(s.act, Act::Slide(Slide::IconSize)));
        assert!(has(Page::Apps) && !has(Page::Bar));
    }
}
