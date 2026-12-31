//! Sticky notes: cards of all colours to write on, in a window that floats like the clipboard and folds into a small island too.
use super::gadget::GRIP;
use super::manager;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::Gfx;
use smooth_core::color::{rgb, Color};
use smooth_core::date::{minutes, Date};
use smooth_core::i18n::{capital, long_date, month_first, month_year, tr, weekday, weekday_short};
use smooth_core::stickies::{Hand, Look, Paper, Size, Sticky, Which, COLOURS};
use smooth_core::{rect, Rect};

const USUAL: (f32, f32) = (300.0, 460.0);
pub const WIDE: (f32, f32) = (220.0, 1200.0);
pub const TALL: (f32, f32) = (200.0, 1400.0);
const PAD: f32 = 12.0;
const GAP: f32 = 10.0;
/// From this width on there is one more beside it.
const CARD: f32 = 200.0;
const EDGE: f32 = 12.0;
const FOOT: f32 = 34.0;
const LEAST: f32 = 40.0;
/// A line that says when.
const INFO: f32 = 19.0;
/// The name of a day above its notes.
const HEAD: f32 = 26.0;
const ROW: f32 = 30.0;
/// A week in the small calendar, and the names of the days above.
const WEEK: f32 = 26.0;
const NAMES: f32 = 18.0;
/// How many of the past are shown at once.
pub const SOME: usize = 60;

pub fn shape(st: &State) -> (f32, f32) {
    st.desk.board.unwrap_or(USUAL)
}
/// How tall what is said is there.
pub fn measure(gfx: &Gfx, st: &State) -> f32 {
    let mut h = 0.0;
    let ctx = Ctx { apps: 0, monitor: 0, w: shape(st).0, h: 1000.0 };
    if let Some(n) = &st.desk.notice {
        let _ = gfx.offscreen(1, 1, 1.0, |p| h = manager::notice_tall(&Ui::new(p, st, ctx), shape(st).0 - 2.0 * PAD, &n.0, &n.1));
    }
    h
}
pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    if st.desk.folded {
        return super::folded::size(st, sh, crate::win::Role::Notes);
    }
    let s = shape(st);
    (s.0.min(ctx.w - 24.0), s.1.min(ctx.h - 24.0))
}
fn colour(s: &Sticky) -> Color {
    rgb(COLOURS[s.colour as usize % COLOURS.len()])
}
fn day(st: &State, d: Date) -> String {
    let today = st.today();
    match d.days() - today.days() {
        0 => tr("Today").into(),
        1 => tr("Tomorrow").into(),
        -1 => tr("Yesterday").into(),
        2..=6 => capital(weekday(d.weekday())),
        _ if d.y == today.y => capital(&long_date(d)),
        _ => format!("{} {}", capital(&long_date(d)), d.y),
    }
}
/// The day and the time of a moment, with figures only where there is no room for words.
fn when(st: &State, sh: &Shared, at: i64, w: f32) -> String {
    let (d, time) = (Date::of(at), st.clock(minutes(at)));
    let said = format!("{}, {time}", day(st, d));
    if sh.measure(&said, 11.5, 600, None).0 <= w {
        return said;
    }
    let (a, b) = if month_first() { (d.m, d.d) } else { (d.d, d.m) };
    format!("{a}/{b}/{}, {time}", d.y)
}
/// What a note says about itself below its text: a sign, a moment, and whether that is over.
fn infos(st: &State, s: &Sticky) -> Vec<(char, i64, bool)> {
    let mut v = vec![];
    v.extend(s.done.map(|at| (g::CHECK, at, false)));
    v.extend(s.alarm.map(|at| (g::BELL, at, at <= st.now)));
    v
}
/// The first day the small calendar shows, how many weeks, and how tall it is.
fn weeks(st: &State) -> (Date, usize, f32) {
    let month = st.desk.notes.month(st.today());
    let first = month.week_start(st.cfg.general.week_starts_monday);
    let n = ((month.days() - first.days()) as usize + month.month_len() as usize).div_ceil(7);
    (first, n, ROW + NAMES + n as f32 * WEEK)
}
/// Whether that tool is open on it, and how tall it is.
fn tool(st: &State, s: &Sticky) -> Option<(NoteTool, f32)> {
    let t = st.desk.notes.tool.filter(|t| t.0 == s.id && s.open())?.1;
    Some((
        t,
        8.0 + match t {
            NoteTool::Look => 5.0 * ROW + 12.0,
            NoteTool::Day => weeks(st).2 + if s.day.is_some() { ROW + 4.0 } else { 0.0 },
            NoteTool::Alarm => weeks(st).2 + ROW + 4.0 + if s.alarm.is_some() { ROW + 4.0 } else { 0.0 },
        },
    ))
}

#[derive(Clone, Debug, PartialEq)]
enum Item {
    Day(String),
    Note(u32),
    /// There are older ones.
    More,
}
/// The notes of a day, and what it is called.
type Group<'a> = (Option<String>, Vec<&'a Sticky>);
/// What is shown on this page, day by day where that matters.
fn groups(st: &State) -> (Vec<Group<'_>>, bool) {
    let (view, today) = (&st.desk.notes, st.today());
    let (mut all, by_day): (Vec<&Sticky>, bool) = match view.tab {
        NoteTab::Now => (st.stickies.now(today).collect(), false),
        NoteTab::Planned => (st.stickies.planned(today), true),
        NoteTab::History => (st.stickies.history(view.which, st.draft(Field::StickyFind)), true),
    };
    let more = view.tab == NoteTab::History && all.len() > view.most();
    if more {
        all.truncate(view.most());
    }
    if !by_day {
        return (vec![(None, all)], false);
    }
    let mut v: Vec<Group> = vec![];
    let mut last = None;
    for s in all {
        if last != Some(s.of()) {
            last = Some(s.of());
            v.push((Some(s.of().map_or(tr("Earlier").into(), |d| day(st, d))), vec![]));
        }
        v.last_mut().unwrap().1.push(s);
    }
    (v, more)
}
/// Where each of them is in a space that wide, and how tall all of them are. The next one goes where there is most room.
fn cards(sh: &Shared, st: &State, w: f32) -> (Vec<(Item, Rect)>, f32) {
    let n = (((w + GAP) / (CARD + GAP)) as usize).max(1);
    let each = (w - GAP * (n - 1) as f32) / n as f32;
    let (mut out, mut y) = (vec![], 0.0f32);
    let (groups, more) = groups(st);
    for (name, notes) in groups {
        if let Some(t) = name {
            out.push((Item::Day(t), rect(0.0, y, w, HEAD)));
            y += HEAD;
        }
        let mut ends = vec![y; n];
        for s in notes {
            let at = (0..n).min_by(|a, b| ends[*a].total_cmp(&ends[*b])).unwrap();
            let text = lines_tall(sh, st, Field::Sticky(s.id), each - 2.0 * EDGE, s.look.size.points()).max(LEAST);
            let tall = EDGE + text + infos(st, s).len() as f32 * INFO + FOOT + tool(st, s).map_or(0.0, |t| t.1);
            out.push((Item::Note(s.id), rect(at as f32 * (each + GAP), ends[at], each, tall)));
            ends[at] += tall + GAP;
        }
        y = ends.into_iter().fold(y, f32::max);
    }
    if more {
        out.push((Item::More, rect(0.0, y, w, 32.0)));
        y += 32.0;
    }
    (out, y + 2.0)
}

/// One of a few. Where their names have no room there are signs, which say their name when the pointer rests on them.
fn choice(ui: &mut Ui, r: Rect, items: &[(char, &'static str, bool, Act)]) {
    if items.iter().map(|i| ui.segment(i.1) + 3.0).sum::<f32>() + 3.0 <= r.w {
        let named: Vec<_> = items.iter().map(|i| (i.1.to_string(), i.2, i.3.clone())).collect();
        return ui.segments(r, &named);
    }
    let c = ui.c;
    ui.p.fill(r, 12.0, c.well);
    for ((glyph, name, on, act), cell) in items.iter().zip(r.inset(3.0, 3.0).columns(items.len(), 3.0)) {
        if *on {
            ui.p.fill(cell, 9.5, c.raised);
        }
        ui.p.icon(*glyph, cell, 13.0, if *on { c.text } else { c.dim });
        let s = ui.spot(cell, name, 9.5, act.clone());
        (s.role, s.tip) = (Role::Radio(*on), Some((*name).into()));
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    if st.desk.folded {
        return super::folded::draw(ui, crate::win::Role::Notes);
    }
    let view = &st.desk.notes;
    let mut top = a.cut_top(GRIP).inset(PAD, 0.0);
    let hide = tr("Hide the notes");
    let small = tr("Make it small");
    let new = if view.tab == NoteTab::Planned { tr("Note for a day") } else { tr("New note") };
    for (glyph, label, act) in [(g::CLOSE, hide, super::settings::show_stickies(st)), (g::FOLD, small, Act::Fold(true)), (g::ADD, new, Act::StickyAdd)] {
        ui.icon_button(top.cut_right(34.0).center(32.0, 32.0), glyph, label, act).tip = Some(label.into());
    }
    ui.p.icon(g::NOTE, top.cut_left(18.0), 15.0, c.accent);
    top.cut_left(9.0);
    ui.text(tr("Notes"), top, 13.5, 600, c.text);

    let mut a = a.inset(PAD, 0.0);
    a.cut_bottom(PAD);
    let tabs = [(g::NOTE, tr("Now"), NoteTab::Now), (g::CALENDAR, tr("Planned"), NoteTab::Planned), (g::HISTORY, tr("History"), NoteTab::History)];
    choice(ui, a.cut_top(34.0), &tabs.map(|(i, name, t)| (i, name, view.tab == t, Act::StickyTab(t))));
    a.cut_top(GAP);
    if view.tab == NoteTab::History {
        ui.field(a.cut_top(34.0), Field::StickyFind, tr("Find a note"), Some(g::SEARCH), 13.0);
        a.cut_top(6.0);
        let which = [(g::LIST, tr("All"), Which::All), (g::CLOCK, tr("Pending"), Which::Open), (g::CHECK, tr("Completed"), Which::Done)];
        choice(ui, a.cut_top(32.0), &which.map(|(i, name, w)| (i, name, view.which == w, Act::StickyWhich(w))));
        a.cut_top(GAP);
    }
    if let Some((title, body, _)) = &st.desk.notice {
        let r = a.cut_bottom(st.desk.notice_tall.min(a.h / 2.0));
        a.cut_bottom(GAP);
        manager::notice(ui, r, title, body);
    }
    if st.stickies.can_put_back() {
        let label = tr("Put the last one back");
        let r = a.cut_bottom(32.0);
        a.cut_bottom(GAP);
        ui.button(r, Some(g::UNDO), label, Kind::Quiet, Act::StickyBack);
    }
    let (all, h) = cards(ui.p.shared(), st, a.w);
    if all.is_empty() {
        let (glyph, title, sub) = match view.tab {
            NoteTab::Now => (g::NOTE, tr("No notes yet"), tr("They stay here until you throw them away")),
            NoteTab::Planned => (g::CALENDAR, tr("Nothing planned"), tr("Notes for a later day wait here")),
            NoteTab::History => (g::HISTORY, tr("Nothing found"), ""),
        };
        let sub = if ui.p.measure(sub, 12.0, 400) < a.w { sub } else { "" };
        ui.empty(rect(a.x - 20.0, a.y, a.w + 40.0, a.h - 40.0), glyph, title, sub);
        if view.tab != NoteTab::History {
            let w = (ui.p.measure(new, 13.0, 600) + 60.0).min(a.w);
            ui.button(rect(a.cx() - w / 2.0, a.cy() + 26.0, w, 32.0), Some(g::ADD), new, Kind::Normal, Act::StickyAdd);
        }
        return;
    }
    ui.out.body = Some((a, h));
}

pub fn body(ui: &mut Ui) {
    let (st, c, a) = (ui.st, ui.c, ui.p.area());
    for (item, r) in cards(ui.p.shared(), st, a.w).0 {
        match item {
            Item::Day(t) => ui.text(&t, rect(r.x + 2.0, r.y, r.w - 4.0, r.h - 4.0), 12.0, 600, c.dim),
            Item::More => drop(ui.button(r, Some(g::DOWN), tr("Show older notes"), Kind::Quiet, Act::StickyMore)),
            Item::Note(id) => {
                if let Some(s) = st.stickies.get(id) {
                    note(ui, s, r);
                    ui.c = c;
                }
            }
        }
    }
}

/// The colours of what is written on paper instead of glass.
fn ink(ui: &Ui, own: Color) -> smooth_core::color::Palette {
    let ink = rgb(0x1b1c20);
    smooth_core::color::Palette {
        text: ink,
        dim: ink.alpha(0.74),
        faint: ink.alpha(0.6),
        track: ink.alpha(0.11),
        well: ink.alpha(0.09),
        raised: Color::WHITE.alpha(0.55),
        line: ink.alpha(0.2),
        accent: own.mix(ink, 0.72),
        on_accent: Color::WHITE,
        bad: rgb(0x9c1522),
        ..ui.c
    }
}
/// The card itself. `pitch`: from one line of the text to the next, and where the first one ends.
fn paper(ui: &mut Ui, r: Rect, look: Look, own: Color, on: bool, (first, pitch): (f32, f32)) {
    const ROUND: f32 = 14.0;
    if look.paper == Paper::Glass {
        ui.p.fill(r, ROUND, own.alpha(if on { 0.34 } else { 0.24 }));
        ui.p.stroke(r, ROUND, 1.0, own.alpha(0.5));
        return;
    }
    let light = own.mix(Color::WHITE, 0.22);
    ui.p.fill_gradient(r, ROUND, &[(0.0, light), (1.0, own.mix(Color::WHITE, 0.06))], false);
    ui.p.stroke(r, ROUND, 1.0, if on { ui.c.text.alpha(0.55) } else { ui.c.text.alpha(0.14) });
    // A line ends where the corner begins to turn.
    let turn = |near: f32| ROUND - (ROUND * ROUND - (ROUND - near.clamp(0.0, ROUND)).powi(2)).sqrt();
    let ruled = ui.c.text.alpha(0.13);
    if look.paper != Paper::Solid && pitch > 4.0 {
        let mut y = r.y + first;
        while look.paper == Paper::Squared && y - pitch > r.y + 2.0 {
            y -= pitch;
        }
        while y < r.bottom() - 2.0 {
            let x = 1.0 + turn((y - r.y).min(r.bottom() - y));
            ui.p.fill(rect(r.x + x, y, r.w - 2.0 * x, 1.0), 0.0, ruled);
            y += pitch;
        }
    }
    if look.paper == Paper::Squared && pitch > 4.0 {
        let mut x = r.x + EDGE - 4.0;
        while x < r.right() - 2.0 {
            let y = 1.0 + turn((x - r.x).min(r.right() - x));
            ui.p.fill(rect(x, r.y + y, 1.0, r.h - 2.0 * y), 0.0, ruled);
            x += pitch;
        }
    }
}

fn note(ui: &mut Ui, s: &Sticky, r: Rect) {
    let (st, f, own, size) = (ui.st, Field::Sticky(s.id), colour(s), s.look.size.points());
    if s.look.paper != Paper::Glass {
        ui.c = ink(ui, own);
    }
    let sh = ui.p.shared();
    let line = |t: &str| sh.in_family(s.look.hand.family(), || sh.measure(t, size, s.look.weight(), Some(1e4)).1);
    let one = line("A");
    paper(ui, r, s.look, if s.open() { own } else { own.mix(rgb(0x8b8f99), 0.45) }, st.field == Some(f), (EDGE + one - 1.0, line("A\nA") - one));
    let c = ui.c;
    let (open, about) = (tool(st, s), infos(st, s));
    let mut a = rect(r.x + EDGE, r.y + EDGE, r.w - 2.0 * EDGE, r.h - EDGE);
    let below = open.map_or(0.0, |t| t.1);
    let mut panel = a.cut_bottom(below);
    let mut foot = a.cut_bottom(FOOT);
    foot = rect(r.x + 6.0, foot.y, r.w - 12.0, FOOT - 4.0);
    for (glyph, at, over) in about.into_iter().rev() {
        let mut q = a.cut_bottom(INFO);
        let col = if over { c.bad } else { c.dim };
        ui.p.icon(glyph, q.cut_left(13.0), 11.5, col);
        q.cut_left(6.0);
        ui.text(&when(st, sh, at, q.w), q, 11.5, 600, col);
    }
    if s.open() {
        ui.edit_lines(a, f, tr("Write something"), size);
    } else {
        sh.in_family(s.look.hand.family(), || {
            ui.lines(&s.text, a, size, s.look.weight(), c.dim);
            for m in sh.marks_in(&s.text, size, s.look.weight(), Some(a.w), (0, s.text.chars().count())).iter().filter(|m| m.w > 4.0) {
                ui.p.fill(rect(a.x + m.x, a.y + m.cy() + size * 0.06, m.w, 1.3), 0.6, c.dim);
            }
        });
    }

    let gone = tr("Throw it away");
    let mut button = |ui: &mut Ui, right: bool, glyph: char, name: &str, on: bool, act: Act| {
        let q = if right { foot.cut_right(32.0) } else { foot.cut_left(32.0) }.center(28.0, 28.0);
        if on {
            ui.p.fill(q, 9.0, c.track);
        }
        ui.p.icon(glyph, q, 14.0, if on { c.text } else { c.dim });
        let s = ui.spot(q, name, 9.0, act);
        s.tip = Some(name.into());
    };
    button(ui, true, g::DELETE, gone, false, Act::StickyDelete(s.id));
    if !s.open() {
        button(ui, false, g::UNDO, tr("Not completed after all"), false, Act::StickyDone(s.id, false));
        // There is no field that says what is on it.
        if let Some(x) = ui.out.spots.last_mut() {
            x.detail = s.text.clone();
        }
        return;
    }
    button(ui, false, g::DONE, tr("Complete"), false, Act::StickyDone(s.id, true));
    let is = |t: NoteTool| open.is_some_and(|o| o.0 == t);
    for (glyph, name, t, set) in
        [(g::BRUSH, tr("How it looks"), NoteTool::Look, false), (g::CALENDAR, tr("Show it on a day"), NoteTool::Day, s.day.is_some()), (g::BELL, tr("Remind me"), NoteTool::Alarm, s.alarm.is_some())]
    {
        button(ui, false, glyph, name, is(t) || set, Act::StickyTool(s.id, t));
    }
    if open.is_some() {
        ui.out.opened = Some(rect(panel.x, panel.y - FOOT, panel.w, panel.h + FOOT));
    }
    panel.cut_top(2.0);
    match open.map(|o| o.0) {
        Some(NoteTool::Look) => looks(ui, s, panel),
        Some(NoteTool::Day) => {
            month(ui, panel.cut_top(weeks(st).2), s.day, |d| Act::StickyDay(s.id, Some(d)));
            if s.day.is_some() {
                panel.cut_top(4.0);
                ui.button(panel.cut_top(ROW), None, tr("Show it always"), Kind::Normal, Act::StickyDay(s.id, None));
            }
        }
        Some(NoteTool::Alarm) => {
            month(ui, panel.cut_top(weeks(st).2), s.alarm.map(Date::of), |d| Act::StickyRing(s.id, Ring::Day(d)));
            panel.cut_top(4.0);
            let mut q = panel.cut_top(ROW);
            for (right, glyph, name, by) in [(false, g::MINUS, tr("Earlier"), -15), (true, g::ADD, tr("Later"), 15)] {
                let b = if right { q.cut_right(ROW) } else { q.cut_left(ROW) };
                ui.p.fill(b, 11.0, c.track);
                ui.icon_button(b, glyph, name, Act::StickyRing(s.id, Ring::By(by))).glow = Some(11.0);
            }
            ui.field(q.inset(6.0, 0.0), Field::StickyTime(s.id), &st.clock(9 * 60), Some(g::CLOCK), 13.0);
            if s.alarm.is_some() {
                panel.cut_top(4.0);
                ui.button(panel.cut_top(ROW), None, tr("No alarm"), Kind::Normal, Act::StickyRing(s.id, Ring::Off));
            }
        }
        None => {}
    }
}

/// Everything about how a note looks.
fn looks(ui: &mut Ui, s: &Sticky, mut a: Rect) {
    let c = ui.c;
    let set = |f: fn(&mut Look, usize), n: usize| {
        let mut l = s.look;
        f(&mut l, n);
        Act::StickyLook(s.id, l)
    };
    let cell = |ui: &mut Ui, q: Rect, on: bool, name: &str, act: Act| {
        if on {
            ui.p.fill(q, 8.0, c.raised);
        }
        let x = ui.spot(q, name, 8.0, act);
        (x.role, x.tip) = (Role::Radio(on), Some(name.into()));
    };
    for row in 0..2 {
        for (i, q) in a.cut_top(ROW).columns(5, 0.0).into_iter().enumerate() {
            let n = row * 5 + i;
            let (q, own) = (q.center(26.0, 26.0), rgb(COLOURS[n]));
            if s.colour as usize == n {
                ui.p.stroke(q, 13.0, 2.0, c.text);
            }
            ui.p.circle(q.cx(), q.cy(), 9.0, own);
            ui.p.stroke(q.center(18.0, 18.0), 9.0, 1.0, c.line);
            let x = ui.spot(q, tr("Colour"), 13.0, Act::StickyColour(s.id, n as u8));
            (x.role, x.detail) = (Role::Radio(s.colour as usize == n), (n + 1).to_string());
        }
    }
    let row = |ui: &Ui, a: &mut Rect, n: usize| {
        a.cut_top(4.0);
        let r = a.cut_top(ROW);
        ui.p.fill(r, 10.0, c.well);
        r.inset(2.0, 2.0).columns(n, 2.0)
    };
    let hands = [tr("Plain"), tr("Handwriting"), tr("Pen"), tr("Book"), tr("Typewriter")];
    for ((n, q), name) in row(ui, &mut a, Hand::ALL.len()).into_iter().enumerate().zip(hands) {
        cell(ui, q, s.look.hand == Hand::ALL[n], name, set(|l, n| l.hand = Hand::ALL[n], n));
        let sh = ui.p.shared();
        sh.in_family(Hand::ALL[n].family(), || ui.center("Aa", q, 13.0, 400, c.text));
    }
    let sizes = [tr("Small"), tr("Normal"), tr("Large"), tr("Very large")];
    let mut all = row(ui, &mut a, Size::RISING.len() + 1);
    let bold = all.pop().unwrap();
    for ((n, q), name) in all.into_iter().enumerate().zip(sizes) {
        cell(ui, q, s.look.size == Size::RISING[n], name, set(|l, n| l.size = Size::RISING[n], n));
        ui.center("A", q, 11.0 + 3.0 * n as f32, 400, c.text);
    }
    cell(ui, bold, s.look.bold, tr("Bold"), set(|l, _| l.bold = !l.bold, 0));
    if let Some(x) = ui.out.spots.last_mut() {
        x.role = Role::Toggle(s.look.bold);
    }
    ui.center("B", bold, 14.0, 700, c.text);
    let papers = [tr("Glass"), tr("Paper"), tr("Lined"), tr("Squared")];
    for ((n, q), name) in row(ui, &mut a, Paper::ALL.len()).into_iter().enumerate().zip(papers) {
        let p = Paper::ALL[n];
        cell(ui, q, s.look.paper == p, name, set(|l, n| l.paper = Paper::ALL[n], n));
        let (r, own) = (q.center(24.0, 16.0), colour(s));
        ui.p.fill(r, 4.0, own.alpha(if p == Paper::Glass { 0.3 } else { 1.0 }));
        ui.p.stroke(r, 4.0, 1.0, c.dim.alpha(0.5));
        let ruled = rgb(0x1b1c20).alpha(0.5);
        for i in 1..4 {
            if matches!(p, Paper::Lined | Paper::Squared) {
                ui.p.fill(rect(r.x + 2.0, r.y + 4.0 * i as f32, r.w - 4.0, 1.0), 0.0, ruled);
            }
            if p == Paper::Squared {
                ui.p.fill(rect(r.x + 6.0 * i as f32, r.y + 2.0, 1.0, r.h - 4.0), 0.0, ruled);
            }
        }
    }
}

/// A month to choose a day from. What is over cannot be chosen.
fn month(ui: &mut Ui, mut a: Rect, picked: Option<Date>, act: impl Fn(Date) -> Act) {
    let (st, c) = (ui.st, ui.c);
    let (today, shown) = (st.today(), st.desk.notes.month(st.today()));
    let mut head = a.cut_top(ROW);
    ui.icon_button(head.cut_right(26.0).center(26.0, 26.0), g::RIGHT, tr("Later"), Act::StickyMonth(1));
    let back = head.cut_right(26.0).center(26.0, 26.0);
    if shown > Date::new(today.y, today.m, 1) {
        ui.icon_button(back, g::LEFT, tr("Earlier"), Act::StickyMonth(-1));
    }
    ui.text(&month_year(shown), head.inset(4.0, 0.0), 12.5, 600, c.text);
    let (first, n, _) = weeks(st);
    let names: Vec<&str> = (0..7).map(|i| weekday_short(first.add(i).weekday()).trim_end_matches('.')).collect();
    let widest = names.iter().map(|n| ui.p.measure(n, 10.0, 400)).fold(1.0, f32::max);
    for (name, r) in names.into_iter().zip(a.cut_top(NAMES).columns(7, 0.0)) {
        ui.center(name, r, 10.0 * ((r.w - 1.0) / widest).min(1.0), 400, c.faint);
    }
    for week in 0..n as i64 {
        for (i, r) in a.cut_top(WEEK).columns(7, 0.0).into_iter().enumerate() {
            let d = first.add(week * 7 + i as i64);
            if d.m != shown.m {
                continue;
            }
            let (q, on) = (r.center(24.0, 24.0), picked == Some(d));
            if on {
                ui.p.fill(q, 8.0, c.accent);
            } else if d == today {
                ui.p.stroke(q, 8.0, 1.5, c.accent);
            }
            let col = if on { c.on_accent } else { c.text };
            ui.center(&d.d.to_string(), q, 12.0, if on { 600 } else { 400 }, if d < today { c.faint.alpha(0.35) } else { col });
            if d >= today {
                ui.spot(q, &long_date(d), 8.0, act(d)).role = Role::Radio(on);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{demo, stage_stickies, studio, studio_abroad};
    use smooth_core::i18n;

    const SCREEN: Ctx = Ctx { apps: 0, monitor: 1, w: 1920.0, h: 1080.0 };
    fn seen(gfx: &Gfx, st: &mut State) -> (Out, Out) {
        st.desk.notice_tall = measure(gfx, st);
        let s = size(st, &gfx.shared, SCREEN);
        let (mut out, mut inner) = (Out::default(), Out::default());
        gfx.offscreen(s.0 as u32, s.1 as u32, 1.0, |q| {
            let mut ui = Ui::new(q, st, SCREEN);
            draw(&mut ui);
            out = ui.out;
            if let Some((r, h)) = out.body {
                q.inner(rect(r.x, r.y, r.w, h), |q| {
                    let mut ui = Ui::new(q, st, SCREEN);
                    body(&mut ui);
                    inner = ui.out;
                });
            }
        })
        .unwrap();
        (out, inner)
    }
    const VIEWS: [(NoteTab, Option<NoteTool>); 6] =
        [(NoteTab::Now, None), (NoteTab::Now, Some(NoteTool::Look)), (NoteTab::Now, Some(NoteTool::Day)), (NoteTab::Now, Some(NoteTool::Alarm)), (NoteTab::Planned, None), (NoteTab::History, None)];
    /// The first note of the page has that tool open.
    fn turn(st: &mut State, (tab, tool): (NoteTab, Option<NoteTool>)) -> u32 {
        st.desk.notes = NoteView { tab, ..Default::default() };
        let id = groups(st).0[0].1[0].id;
        st.desk.notes.tool = tool.map(|t| (id, t));
        id
    }
    fn acts(o: &Out) -> Vec<&Act> {
        o.spots.iter().map(|s| &s.act).collect()
    }
    #[test]
    fn notes_lie_beside_each_other_with_every_tool() {
        let (gfx, _queue) = studio();
        let mut st = demo(true, None, None);
        stage_stickies(&mut st);
        for view in VIEWS {
            turn(&mut st, view);
            for w in [WIDE.0, USUAL.0, 460.0, WIDE.1] {
                st.desk.board = Some((w, 700.0));
                let (out, inner) = seen(&gfx, &mut st);
                let (list, h) = out.body.unwrap();
                let all = cards(&gfx.shared, &st, list.w).0;
                for (i, (_, a)) in all.iter().enumerate() {
                    assert!(a.x >= 0.0 && a.right() <= list.w + 0.01 && a.bottom() <= h, "{w}: {a:?}");
                    assert!(all[..i].iter().all(|(_, b)| a.x >= b.right() || b.x >= a.right() || a.y >= b.bottom() || b.y >= a.bottom()), "{w}: none lies over another");
                }
                // Whatever can be clicked is on a card, and nothing on it covers another.
                for (i, s) in inner.spots.iter().enumerate() {
                    assert!(all.iter().any(|(_, r)| s.r.x >= r.x - 0.01 && s.r.right() <= r.right() + 0.01 && s.r.y >= r.y && s.r.bottom() <= r.bottom() + 0.01), "{view:?} {w}: {}", s.label);
                    let meets = |b: &Spot| s.r.x + 0.1 < b.r.right() && b.r.x + 0.1 < s.r.right() && s.r.y + 0.1 < b.r.bottom() && b.r.y + 0.1 < s.r.bottom();
                    assert!(!inner.spots[..i].iter().any(meets), "{view:?} {w}: {}", s.label);
                }
            }
        }
        st.desk.board = Some((460.0, 700.0));
        turn(&mut st, VIEWS[0]);
        assert!(cards(&gfx.shared, &st, 436.0).0[1].1.x > 0.0, "there is room for two");
    }
    #[test]
    fn every_page_has_its_notes_and_what_can_be_done_with_them() {
        let (gfx, _queue) = studio();
        let mut st = demo(true, None, None);
        stage_stickies(&mut st);
        st.desk.board = Some((300.0, 700.0));
        let id = turn(&mut st, VIEWS[0]);
        let (_, o) = seen(&gfx, &mut st);
        for a in [
            Act::Field(Field::Sticky(id)),
            Act::StickyDone(id, true),
            Act::StickyDelete(id),
            Act::StickyTool(id, NoteTool::Look),
            Act::StickyTool(id, NoteTool::Day),
            Act::StickyTool(id, NoteTool::Alarm),
        ] {
            assert!(acts(&o).contains(&&a), "{a:?}");
        }
        assert_eq!(o.edits.len(), 4, "what is planned and what is completed is elsewhere");
        turn(&mut st, VIEWS[1]);
        let (_, o) = seen(&gfx, &mut st);
        let n = |f: fn(&Act) -> bool| acts(&o).into_iter().filter(|a| f(a)).count();
        assert_eq!(n(|a| matches!(a, Act::StickyColour(..))), COLOURS.len());
        assert_eq!(n(|a| matches!(a, Act::StickyLook(..))), Hand::ALL.len() + Size::RISING.len() + 1 + Paper::ALL.len());
        turn(&mut st, VIEWS[4]);
        let (_, o) = seen(&gfx, &mut st);
        assert_eq!(o.edits.len(), 2);
        // There everything is, and the completed ones cannot be written on.
        turn(&mut st, VIEWS[5]);
        let (_, o) = seen(&gfx, &mut st);
        assert_eq!((o.edits.len(), acts(&o).iter().filter(|a| matches!(a, Act::StickyDone(_, false))).count()), (6, 2));
        let days: Vec<_> = cards(&gfx.shared, &st, 276.0).0.into_iter().filter_map(|(i, _)| if let Item::Day(d) = i { Some(d) } else { None }).collect();
        assert_eq!(days.len(), 5);
        assert_eq!(days[1..4], ["Tomorrow", "Today", "Yesterday"]);
        st.desk.notes.which = Which::Done;
        assert_eq!(seen(&gfx, &mut st).1.edits.len(), 0);
        st.desk.notes.which = Which::All;
        st.drafts.insert(Field::StickyFind, smooth_core::edit::TextBox::new("oat"));
        assert_eq!(seen(&gfx, &mut st).1.edits.len(), 1);
    }
    #[test]
    fn only_a_day_to_come_can_be_chosen() {
        let (gfx, _queue) = studio();
        let mut st = demo(true, None, None);
        stage_stickies(&mut st);
        turn(&mut st, VIEWS[2]);
        let today = st.today();
        let days = |o: &Out| o.spots.iter().filter_map(|s| if let Act::StickyDay(_, Some(d)) = s.act { Some(d) } else { None }).collect::<Vec<_>>();
        let got = days(&seen(&gfx, &mut st).1);
        assert_eq!((got[0], got.len()), (today, (today.month_len() - today.d) as usize + 1));
        // For all months of some years, all of their days.
        for n in 1..40 {
            let m = today.add_months(n);
            st.desk.notes.month = Some(m);
            assert_eq!(days(&seen(&gfx, &mut st).1).len(), m.month_len() as usize, "{m:?}");
        }
    }
    #[test]
    fn older_notes_come_when_they_are_asked_for() {
        let (gfx, _queue) = studio();
        let mut st = demo(true, None, None);
        for n in 0..SOME as i64 + 5 {
            let id = st.stickies.add(st.now - n * 86_400, None).unwrap();
            st.stickies.write(id, "x");
            st.stickies.complete(id, true, st.now);
        }
        st.desk = Desk { running: true, ..Default::default() };
        st.desk.notes.tab = NoteTab::History;
        let count = |st: &State| cards(&gfx.shared, st, 276.0).0.iter().filter(|i| matches!(i.0, Item::Note(_))).count();
        assert_eq!(count(&st), SOME);
        assert!(acts(&seen(&gfx, &mut st).1).contains(&&Act::StickyMore));
        st.desk.notes.pages = 1;
        assert_eq!(count(&st), SOME + 5);
        assert!(!acts(&seen(&gfx, &mut st).1).contains(&&Act::StickyMore));
    }
    #[test]
    fn a_note_grows_with_what_is_written_and_how() {
        let (gfx, _queue) = studio();
        let mut st = demo(true, None, None);
        let id = st.stickies.add(st.now, None).unwrap();
        let tall = |st: &State| cards(&gfx.shared, st, 260.0).1;
        let empty = tall(&st);
        st.drafts.insert(Field::Sticky(id), Field::Sticky(id).with(&"one more line\n".repeat(20)));
        let some = tall(&st);
        assert!(some > empty + 300.0);
        st.stickies.restyle(id, Look { size: Size::Huge, ..Default::default() });
        assert!(tall(&st) > some * 1.3);
    }
    /// What can be read on glass has to be read on paper of every colour too.
    #[test]
    fn every_paper_can_be_read() {
        let (gfx, _queue) = studio();
        let st = demo(true, None, None);
        gfx.offscreen(4, 4, 1.0, |q| {
            let ui = Ui::new(q, &st, SCREEN);
            for own in COLOURS.map(rgb) {
                let (c, light, low) = (ink(&ui, own), own.mix(Color::WHITE, 0.22), own.mix(Color::WHITE, 0.06));
                for p in [light, low, own.mix(rgb(0x8b8f99), 0.45)] {
                    assert!(c.text.contrast(p) >= 4.5, "{own:?}: {}", c.text.contrast(p));
                    assert!(p.mix(rgb(0x1b1c20), 0.74).contrast(p) >= 3.0, "{own:?}: dim");
                }
                assert!(c.accent.contrast(Color::WHITE) >= 4.5);
            }
        })
        .unwrap();
    }
    #[test]
    fn it_fits_in_every_language() {
        let (gfx, _queue) = studio_abroad();
        for l in i18n::locales() {
            i18n::set_language(l.code);
            let mut st = demo(true, None, None);
            let check = |st: &mut State, what: &str| {
                for w in [WIDE.0, USUAL.0] {
                    st.desk.board = Some((w, 640.0));
                    gfx.shared.cut();
                    let (out, _) = seen(&gfx, st);
                    assert_eq!(gfx.shared.cut(), Vec::<String>::new(), "{} {what} {w}", l.code);
                    let s = size(st, &gfx.shared, SCREEN);
                    assert!(out.spots.iter().all(|x| x.r.x >= 0.0 && x.r.right() <= s.0 && x.r.bottom() <= s.1), "{} {what}", l.code);
                }
            };
            for tab in [NoteTab::Now, NoteTab::Planned, NoteTab::History] {
                st.desk.notes.tab = tab;
                check(&mut st, "empty");
            }
            stage_stickies(&mut st);
            for v in VIEWS {
                turn(&mut st, v);
                check(&mut st, &format!("{v:?}"));
            }
            st.stickies.throw(st.stickies.all[0].id);
            check(&mut st, "thrown");
            st.desk.folded = true;
            check(&mut st, "folded");
        }
    }
}
