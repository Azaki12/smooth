//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::{bar, side};
use smooth_compose::painter::Shared;
use smooth_core::config::{Bar, Edge, Island, Share, Stand};
use smooth_core::i18n::backwards;
use smooth_core::layout::{fit_apps, grow, hold, over, put, rest, row_at, spread, Item, Placed, Room};
use smooth_core::{rect, Rect};
use std::cmp::Ordering;

pub const MARGIN: f32 = 8.0;
/// Along the bar of a screen.
pub fn room(st: &State, ctx: Ctx) -> Room {
    let bar = &st.cfg.bar;
    Room { length: bar.edge.along(ctx.w, ctx.h), gap: bar.gap, margin: MARGIN, share: bar.share }
}
/// How far the bar reaches into the screen, without the space around it.
pub fn thick(edge: Edge) -> f32 {
    if edge.upright() {
        side::W
    } else {
        bar::PILL_H
    }
}
/// From one row to the next, where islands stand over each other.
pub fn pitch(edge: Edge) -> f32 {
    MARGIN + if edge.upright() { side::W } else { bar::H }
}
/// The same as `thick` with all rows.
fn deep(st: &State) -> f32 {
    let edge = st.cfg.bar.edge;
    thick(edge) + (st.cfg.bar.rows() - 1) as f32 * pitch(edge)
}
/// The strip kept free for the bar.
pub fn strip(st: &State) -> f32 {
    deep(st) + MARGIN * 2.0 - 4.0
}
/// In which row something is that has its middle at a point: 0 at the edge of the screen, and any part in between.
pub fn row(edge: Edge, ctx: Ctx, at: (f32, f32)) -> f32 {
    (edge.depth(at, (ctx.w, ctx.h)) - MARGIN - thick(edge) / 2.0) / pitch(edge)
}

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    let (order, edge) = (&st.cfg.bar.order, st.cfg.bar.edge);
    // Along the bar, and across it.
    let (all, wide) = if edge.upright() { (ctx.h, ctx.w) } else { (ctx.w, ctx.h) };
    let room = room(st, *ctx);
    let least = room.least();
    let turned = |s: (f32, f32)| if edge.upright() { (s.1, s.0) } else { s };
    let mid = order.iter().position(|i| *i == Island::Pill).unwrap_or(0);
    let by_hand = st.cfg.bar.share == Share::Free;
    // Who shares a place is in one of these, from the edge of the screen on.
    let measured = |i: Island, wish: Option<f32>| Item { kind: i, w: if i == Island::Apps { 0.0 } else { turned(bar::size_to(st, sh, *ctx, i, wish)).0 } };
    // Keep the user's position in the order even when all favourite apps are closed.
    let there = |i: &Island| *i != Island::Tray || bar::pinned_tray(st).next().is_some();
    let mut columns: Vec<Vec<Item<Island>>> =
        st.cfg.bar.columns().into_iter().map(|c| c.into_iter().filter(there).map(|i| measured(i, bar::wish(st, i))).collect()).filter(|c: &Vec<_>| !c.is_empty()).collect();
    // Whoever is longer than need be gives that up before somebody has to go.
    let shorter: Vec<Item<Island>> = columns.iter().flatten().filter(|i| bar::wish(st, i.kind).is_some()).map(|i| measured(i.kind, None)).collect();
    let mut generous = true;
    let long = |c: &[Item<Island>]| c.iter().map(|i| i.w).fold(0.0, f32::max);
    let has = |c: &[Item<Island>], i: Island| c.iter().any(|x| x.kind == i);
    // The apps take what the others leave.
    let n = st.tasks_on(ctx.monitor).len();
    let mut free;
    loop {
        let others: f32 = columns.iter().filter(|c| !has(c, Island::Apps)).map(|c| long(c) + least).sum();
        let beside = columns.iter().find(|c| has(c, Island::Apps)).map_or(0.0, |c| long(c));
        let (one, left) = (10.0 + bar::SLOT, all - MARGIN * 2.0 - others);
        free = left;
        ctx.apps = fit_apps(n, bar::SLOT, one, left);
        if ctx.apps >= n.min(4) && left >= one.max(beside) {
            break;
        }
        if std::mem::take(&mut generous) && !shorter.is_empty() {
            for i in columns.iter_mut().flatten() {
                i.w = shorter.iter().find(|s| s.kind == i.kind).map_or(i.w, |s| i.w.min(s.w));
            }
            continue;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the pill go first. On a bar arranged by hand the place says
        // nothing about that, so whoever was not to be seen before stays away.
        let seen = &st.cfg.bar.seen().widths;
        let far = |i: &Item<Island>| match by_hand {
            true => (!seen.contains_key(&i.kind), i.kind.spare()),
            false => (true, order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid)),
        };
        // Of those that share a place only the widest makes room by going.
        let widest = |c: &Vec<Item<Island>>| c.iter().filter(|i| !i.kind.fixed()).max_by(|a, b| a.w.total_cmp(&b.w)).copied();
        let Some(out) = columns.iter().filter_map(widest).max_by_key(far).map(|i| i.kind) else { break };
        columns.iter_mut().for_each(|c| c.retain(|i| i.kind != out));
        columns.retain(|c| !c.is_empty());
    }
    // Somebody may want fewer of them to be seen, or more room for them.
    let wish = bar::wish(st, Island::Apps).map(|w| w.min(free.max(10.0 + 2.0 * bar::SLOT)));
    if let Some(w) = wish {
        ctx.apps = ctx.apps.min(fit_apps(n, bar::SLOT, 10.0 + bar::SLOT, w));
    }
    for i in columns.iter_mut().flatten().filter(|i| i.kind == Island::Apps) {
        i.w = turned(bar::size_to(st, sh, *ctx, Island::Apps, wish)).0;
    }
    let as_one = |(n, c): (usize, &Vec<Item<Island>>)| (Item { kind: n, w: long(c) }, st.cfg.bar.stand(c[0].kind));
    let mut placed = if by_hand {
        let one = |c: &Vec<Island>| columns.iter().position(|x| has(x, c[0]) || x.iter().any(|i| c.contains(&i.kind))).map(|n| Item { kind: n, w: long(&columns[n]) });
        let whose = |i: Island| columns.iter().position(|c| c.iter().any(|x| st.cfg.bar.column(i).contains(&x.kind)));
        let slots: Vec<_> = st.cfg.bar.slots(all).into_iter().filter_map(|p| Some(Placed { kind: whose(p.kind)?, x: p.x, w: p.w })).collect();
        if !slots.is_empty() {
            let now: Vec<_> = columns.iter().enumerate().map(|(n, c)| Item { kind: n, w: long(c) }).collect();
            hold(&slots, &now, room)
        } else {
            rest(&st.cfg.bar.groups().iter().map(|(at, g)| (*at, g.iter().filter_map(one).collect())).collect::<Vec<_>>(), room)
        }
    } else {
        spread(&columns.iter().enumerate().map(as_one).collect::<Vec<_>>(), room)
    };
    // Those at an end of the bar begin or stop there.
    let ends: Vec<(usize, Stand)> = placed
        .iter()
        .map(|p| {
            let stand = match (by_hand, p.x <= MARGIN + 1.0, p.x + p.w >= all - MARGIN - 1.0) {
                (false, ..) => st.cfg.bar.stand(columns[p.kind][0].kind),
                (_, true, false) => Stand::Start,
                (_, false, true) => Stand::End,
                _ => Stand::Middle,
            };
            (p.kind, stand)
        })
        .collect();
    let stand = |n: usize| ends.iter().find(|e| e.0 == n).map_or(Stand::Middle, |e| e.1);
    if let Some((i, n, s)) = grown.and_then(|(i, s)| Some((i, columns.iter().position(|c| has(c, i))?, s))) {
        // There is a panel now where the ones over it were.
        let c = &mut columns[n];
        c.truncate(c.iter().position(|x| x.kind == i).unwrap_or(0) + 1);
        c.iter_mut().filter(|x| x.kind == i).for_each(|x| x.w = turned(s).0);
        // A panel stays over its island, and one from the side opens away from the pill.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match (stand(n), at.cmp(&mid)) {
            (Stand::Start, _) => 0.0,
            (Stand::End, _) | (_, Ordering::Less) => 1.0,
            (_, Ordering::Equal) => 0.5,
            (_, Ordering::Greater) => 0.0,
        };
        placed = grow(&placed, n, long(&columns[n]), hold, all, least, MARGIN);
    }
    let line = MARGIN + thick(edge) / 2.0;
    let place = |p: Placed<Island>, line: f32| {
        let rest = if edge.upright() || p.kind == Island::Pill { thick(edge) } else { bar::H };
        let deep = match grown {
            Some((i, s)) if i == p.kind => turned(s).1,
            _ if p.kind == Island::Pill => turned(bar::size(st, sh, *ctx, p.kind)).1,
            _ => rest,
        };
        // Panels grow away from the edge.
        let near = line - rest / 2.0;
        let from = if edge.far() { wide - near - deep } else { near };
        ((p.kind, if edge.upright() { rect(from, p.x, deep, p.w) } else { rect(p.x, from, p.w, deep) }), deep - rest)
    };
    let mut out = vec![];
    for p in placed {
        // What stands at an end of the bar begins there in every row.
        let side = match stand(p.kind) {
            Stand::Start => 0.0,
            Stand::Middle => 0.5,
            Stand::End => 1.0,
        };
        let mut line = line;
        for i in &columns[p.kind] {
            let (one, more) = place(Placed { kind: i.kind, x: p.x + ((p.w - i.w) * side).round(), w: i.w }, line);
            out.push(one);
            // A pill with a notification is taller, and the ones over it make room.
            line += pitch(edge) + more;
        }
    }
    out.iter_mut().for_each(|(_, r)| *r = mirrored(edge, *ctx, *r));
    out
}
/// Where one reads from right to left, a bar begins on the right.
pub fn mirrored(edge: Edge, ctx: Ctx, r: Rect) -> Rect {
    if backwards() && !edge.upright() {
        rect(ctx.w - r.right(), r.y, r.w, r.h)
    } else {
        r
    }
}
/// How far along the bar that is, from where it begins.
pub fn along(edge: Edge, ctx: Ctx, (x, y): (f32, f32)) -> f32 {
    let r = mirrored(edge, ctx, rect(x, y, 0.0, 0.0));
    edge.along(r.x, r.y)
}

/// The bar before something on it is dragged, on one screen, as it is counted along the bar.
struct Row {
    room: Room,
    /// The island in question, from where to where it goes.
    own: (f32, f32),
    /// The places of the others: who is there, from where to where.
    others: Vec<(Vec<Island>, (f32, f32))>,
}
impl Row {
    /// With `apart`, those that share the place of the island are among the others.
    fn new(bar: &Bar, ctx: Ctx, all: &[(Island, Rect)], i: Island, apart: bool) -> Option<Row> {
        let edge = bar.edge;
        let span = |r: Rect| {
            let r = mirrored(edge, ctx, r);
            if edge.upright() {
                (r.y, r.bottom())
            } else {
                (r.x, r.right())
            }
        };
        let own = span(all.iter().find(|x| x.0 == i)?.1);
        let mut others: Vec<(Vec<Island>, (f32, f32))> = vec![];
        for (k, r) in all.iter().filter(|x| x.0 != i && (apart || !bar.column(i).contains(&x.0))) {
            match others.last_mut().filter(|o| bar.column(*k).contains(&o.0[0])) {
                Some((there, (from, to))) => {
                    there.push(*k);
                    (*from, *to) = (from.min(span(*r).0), to.max(span(*r).1));
                }
                None => others.push((vec![*k], span(*r))),
            }
        }
        Some(Row { room: Room { length: edge.along(ctx.w, ctx.h), gap: bar.gap, margin: MARGIN, share: bar.share }, own, others })
    }
    fn placed(&self) -> Vec<Placed<Island>> {
        self.others.iter().map(|(who, (from, to))| Placed { kind: who[0], x: *from, w: to - from }).collect()
    }
}
/// The bar with the lengths of everybody on it, so that from now on they stay where they are when one of them changes. `None`: it knows them, or
/// is not arranged by hand.
pub fn noted(st: &State, sh: &Shared, mut ctx: Ctx) -> Option<Bar> {
    let mut bar = st.cfg.bar.clone();
    if bar.share != Share::Free || !bar.seen().widths.is_empty() {
        return None;
    }
    let all = islands(st, sh, &mut ctx, None);
    let row = Row::new(&bar, ctx, &all, all.first()?.0, true)?;
    let own = Placed { kind: all[0].0, x: row.own.0, w: row.own.1 - row.own.0 };
    let mut placed = row.placed();
    match row.others.iter().position(|o| bar.column(own.kind).contains(&o.0[0])) {
        // It shares its place.
        Some(n) => {
            let (from, to) = (own.x.min(placed[n].x), (own.x + own.w).max(placed[n].x + placed[n].w));
            (placed[n].x, placed[n].w) = (from, to - from);
        }
        None => placed.insert(0, own),
    }
    bar.note(&placed, row.room);
    Some(bar)
}
/// The bar once island `i` is let go with its middle at `at`. `was` and `all` are how it was before that one was taken, so that everybody
/// else is where they were, whatever it has passed on its way. `None`: on the way there nobody steps aside.
pub fn dropped(was: &Bar, ctx: Ctx, all: &[(Island, Rect)], i: Island, at: (f32, f32)) -> Option<Bar> {
    let row = Row::new(was, ctx, all, i, true)?;
    let (edge, column, w) = (was.edge, was.column(i), row.own.1 - row.own.0);
    let mates = row.others.iter().position(|o| column.contains(&o.0[0]));
    let deep = self::row(edge, ctx, at);
    // Well above the others it is meant to go on one of them. With one it already shares a place with, it can go below as well.
    let raised = mates.is_none() && deep > 0.4;
    let level = if raised { row_at(deep, 1) } else { row_at(deep, column.iter().position(|c| *c == i).unwrap_or(0)) };
    let along = self::along(edge, ctx, at);
    let places: Vec<(f32, f32)> = row.others.iter().map(|o| ((o.1 .0 + o.1 .1) / 2.0, o.1 .1 - o.1 .0)).collect();
    let mut bar = was.clone();
    if let Some(n) = over(&places, mates, along, w, was.gap).filter(|n| level > 0 || Some(*n) == mates) {
        let there = &row.others[n].0;
        if Some(n) != mates {
            bar.unstack(i);
            bar.settle_as(&row.placed(), row.room);
        }
        bar.stack(i, there[0], level.min(there.len()));
        return Some(bar);
    }
    if raised && places.iter().any(|c| (along - c.0).abs() < (c.1 + w) / 2.0) {
        return None;
    }
    // Only taken, not moved.
    if mates.is_none() && (along - (row.own.0 + row.own.1) / 2.0).abs() < STILL {
        return Some(bar);
    }
    let n = places.iter().filter(|c| c.0 < along).count();
    bar.unstack(i);
    bar.settle_as(&put(&row.placed(), n, Placed { kind: i, x: along - w / 2.0, w }, row.room), row.room);
    Some(bar)
}
/// A hand is never quite still.
const STILL: f32 = 4.0;
/// Where an island can be pulled to another length: this close to its ends.
const END: f32 = 9.0;
/// At which end of an island at `r` the point is: `true` is the one further along the bar.
pub fn end_at(edge: Edge, ctx: Ctx, r: Rect, at: (f32, f32)) -> Option<bool> {
    let (r, p) = (mirrored(edge, ctx, r), along(edge, ctx, at));
    let (from, to) = if edge.upright() { (r.y, r.bottom()) } else { (r.x, r.right()) };
    if !(from..=to).contains(&p) {
        return None;
    }
    [(p - from, false), (to - p, true)].into_iter().find(|e| e.0 < END).map(|e| e.1)
}
/// The bar once the end `far` of island `i` is pulled by `by` along the bar. `was` and `all` as in `dropped`; `least` and `usual` are the lengths it can and would have.
pub fn pulled(was: &Bar, ctx: Ctx, all: &[(Island, Rect)], i: Island, far: bool, by: f32, (least, usual): (f32, f32)) -> Option<Bar> {
    let row = Row::new(was, ctx, all, i, false)?;
    let by_hand = was.share == Share::Free;
    // A row that keeps its middle grows to both sides, so the end would only go half as far as the hand.
    let both = !by_hand && was.share != Share::Even && was.stand(i) == Stand::Middle;
    let most = row.room.length - 2.0 * MARGIN - row.others.iter().map(|o| o.1 .1 - o.1 .0 + row.room.least()).sum::<f32>();
    let w = row.own.1 - row.own.0 + if far { by } else { -by } * if both { 2.0 } else { 1.0 };
    let w = w.clamp(least, most.max(least)).round();
    let same = (w - usual).abs() < STILL;
    let w = if same { usual } else { w };
    let mut bar = was.clone();
    bar.stretch(i, (!same).then_some(w));
    if by_hand {
        // Whoever shares its place may be longer.
        let mates: Vec<Rect> = all.iter().filter(|x| x.0 != i && was.column(i).contains(&x.0)).map(|x| mirrored(was.edge, ctx, x.1)).collect();
        let long = |r: &Rect| if was.edge.upright() { r.h } else { r.w };
        let w = mates.iter().map(long).fold(w, f32::max);
        let x = if far { row.own.0 } else { row.own.1 - w };
        let n = row.others.iter().filter(|o| o.1 .0 < row.own.0).count();
        bar.settle_as(&put(&row.placed(), n, Placed { kind: i, x, w }, row.room), row.room);
    }
    Some(bar)
}

/// Beside the bar, with its middle at that of `from`, `gap` away from `line`, and all of it on the screen. `line` is counted from the edge.
fn beyond(edge: Edge, ctx: Ctx, from: Rect, line: f32, (w, h): (f32, f32)) -> Rect {
    let fit = |at: f32, size: f32, all: f32| at.clamp(MARGIN, (all - size - MARGIN).max(MARGIN));
    let (x, y) = (fit(from.cx() - w / 2.0, w, ctx.w), fit(from.cy() - h / 2.0, h, ctx.h));
    let (x, y) = match edge {
        Edge::Bottom => (x, ctx.h - line - h),
        Edge::Top => (x, line),
        Edge::Left => (line, y),
        Edge::Right => (ctx.w - line - w, y),
    };
    rect(x, y, w, h)
}
/// Keep the whole row clear, even when a notification makes the pill taller.
pub fn popover(st: &State, ctx: Ctx, from: Rect, size: (f32, f32)) -> Rect {
    let edge = st.cfg.bar.edge;
    let gap = if st.cfg.bar.magnify { 16.0 } else { 10.0 };
    let deep = deep(st) + if edge.upright() { 0.0 } else { bar::pill_height(st) - bar::PILL_H };
    let inset = MARGIN + deep + gap;
    let (most_w, most_h) = if edge.upright() { (ctx.w - inset - MARGIN, ctx.h - 2.0 * MARGIN) } else { (ctx.w - 2.0 * MARGIN, ctx.h - inset - MARGIN) };
    beyond(edge, ctx, from, inset, (size.0.min(most_w.max(1.0)), size.1.min(most_h.max(1.0))))
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let edge = st.cfg.bar.edge;
    let far = match edge {
        Edge::Bottom => ctx.h - from.y,
        Edge::Top => from.bottom(),
        Edge::Left => from.right(),
        Edge::Right => ctx.w - from.x,
    };
    let r = beyond(edge, ctx, from, far.max(MARGIN + thick(edge) - 3.0) + gap, s);
    let fit = |at: f32, size: f32, all: f32| at.clamp(MARGIN, (all - size - MARGIN).max(MARGIN));
    rect(fit(r.x, s.0, ctx.w), fit(r.y, s.1, ctx.h), s.0, s.1)
}
/// The line that is there while everything shakes. It leaves room to put an island over the others.
pub fn aloft(st: &State, ctx: Ctx, from: Rect, s: (f32, f32)) -> Rect {
    let edge = st.cfg.bar.edge;
    beyond(edge, ctx, from, MARGIN + deep(st) + if st.cfg.bar.rows() < Bar::ROWS { pitch(edge) } else { 0.0 } + 10.0, s)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let edge = st.cfg.bar.edge;
    let strip = strip(st);
    let (near, line) = match edge {
        Edge::Bottom => (y > ctx.h - strip, rect(x, ctx.h - strip, 0.0, 0.0)),
        Edge::Top => (y < strip, rect(x, strip, 0.0, 0.0)),
        Edge::Left => (x < strip, rect(strip, y, 0.0, 0.0)),
        Edge::Right => (x > ctx.w - strip, rect(ctx.w - strip, y, 0.0, 0.0)),
    };
    if near {
        return above(st, ctx, line, s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    let x = if backwards() { x - s.0 } else { x };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// Hangs from its upper right corner, whatever its size, and stays on the screen.
pub fn hang(ctx: Ctx, corner: (f32, f32), s: (f32, f32)) -> Rect {
    let fit = |at: f32, size: f32, all: f32| at.clamp(MARGIN, (all - size - MARGIN).max(MARGIN));
    rect(fit(corner.0 - s.0, s.0, ctx.w), fit(corner.1, s.1, ctx.h), s.0, s.1)
}
/// The same in a window without a bar: a menu at a point, or a word about what is at `from`, over it if there is room.
pub fn beside(ctx: Ctx, from: Rect, s: (f32, f32), menu: bool) -> Rect {
    let (x, y) = match menu {
        true => (if backwards() { from.x - s.0 } else { from.x }, if from.y + s.1 > ctx.h - MARGIN { from.y - s.1 } else { from.y }),
        false => (from.cx() - s.0 / 2.0, if from.y - 9.0 - s.1 > MARGIN { from.y - 9.0 - s.1 } else { from.bottom() + 9.0 }),
    };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    const GAP: f32 = 8.0;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        (Ctx { apps: 0, monitor: 0, w, h }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn a_bar_begins_on_the_right_where_one_reads_from_there() {
        let (gfx, _studio) = crate::render::studio_abroad();
        let mut st = crate::render::demo(true, None, None);
        for edge in Edge::ALL.iter().copied() {
            st.cfg.bar.edge = edge;
            let mut ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };
            smooth_core::i18n::set_language("ar");
            let there = islands(&st, &gfx.shared, &mut ctx, None);
            // Laid out as in English, with the texts of the other one.
            let begin = |i: Island| there.iter().find(|x| x.0 == i).map(|x| super::along(edge, ctx, (x.1.cx(), x.1.cy())));
            let columns: Vec<_> = st.cfg.bar.columns().into_iter().filter(|c| !c.contains(&Island::ShowDesktop)).filter_map(|c| begin(c[0])).collect();
            assert!(columns.len() > 3 && columns.windows(2).all(|p| p[0] < p[1]), "{edge:?}: {columns:?}");
            if !edge.upright() {
                assert!(there[0].1.cx() > there.last().unwrap().1.cx(), "{edge:?}: {there:?}");
            }
            // Who is held over its own place stays there.
            for (i, r) in &there {
                assert_eq!(dropped(&st.cfg.bar, ctx, &there, *i, (r.cx(), r.cy())).as_ref(), Some(&st.cfg.bar), "{edge:?} {i:?}");
            }
            smooth_core::i18n::set_language("en");
        }
    }
    #[test]
    fn tray_only_takes_space_for_visible_pins() {
        let (_english, sh) = (crate::render::english(), shared());
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let original = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        let mut icon = smooth_platform::tray::Icon::default();
        icon.pin_key = "app:chat:1".into();
        icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
        st.tray.push(icon);
        let shown = islands(&st, &sh, &mut ctx, None);
        assert!(shown.iter().any(|(i, r)| *i == Island::Tray && r.w > 0.0));
        st.tray[0].hidden = true;
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        st.tray[0].hidden = false;
        assert_eq!(islands(&st, &sh, &mut ctx, None), shown);
        for i in 2..=30 {
            let mut other = st.tray[0].clone();
            other.pin_key = format!("app:chat:{i}");
            st.cfg.bar.toggle_tray_pin(&other.pin_key);
            st.tray.push(other);
        }
        let width = bar::size(&st, &sh, ctx, Island::Tray).0;
        assert!(width > 42.0 && width <= ctx.w * 0.2);
    }

    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let (_english, sh) = (crate::render::english(), shared());
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for (grown, rings) in [(None, false), (None, true), (Some((Island::Pill, (456.0, 700.0))), false), (Some((Island::Status, (384.0, 500.0))), false)] {
                let (mut ctx, mut st) = screen(w, h);
                if rings {
                    // As wide as the pill gets.
                    let long = |n| vec!["Remind me again at a much later time".to_string(); n];
                    st.calls = vec![smooth_platform::calls::Call { title: long(1).remove(0), buttons: long(3), choices: long(2), ..Default::default() }];
                }
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Pill));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    #[test]
    fn popovers_clear_the_bar_on_every_edge() {
        let (_english, sh) = (crate::render::english(), shared());
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0), (540.0, 960.0)] {
            let (mut ctx, mut st) = screen(w, h);
            for edge in Edge::ALL.iter().copied() {
                st.cfg.bar.edge = edge;
                let row = islands(&st, &sh, &mut ctx, None);
                for (_, from) in &row {
                    for size in [(640.0, 740.0), (800.0, 478.0), (384.0, 500.0)] {
                        let r = popover(&st, ctx, *from, size);
                        assert!(r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN, "{r:?} on {w}x{h}");
                        for (_, island) in &row {
                            match edge {
                                Edge::Bottom => assert!(r.bottom() + 10.0 <= island.y),
                                Edge::Top => assert!(r.y >= island.bottom() + 10.0),
                                Edge::Left => assert!(r.x >= island.right() + 10.0),
                                Edge::Right => assert!(r.right() + 10.0 <= island.x),
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn start_and_search_share_an_anchor() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.magnify = false;
        let button = rect(902.0, 1033.0, 36.0, 32.0);
        for size in [(640.0, 615.0), (800.0, 478.0)] {
            let r = popover(&st, ctx, button, size);
            assert_eq!((r.w, r.h), size);
            assert_eq!(r.cx(), button.cx());
            assert_eq!(r.bottom(), ctx.h - MARGIN - bar::PILL_H - 10.0);
        }
    }
    #[test]
    fn the_button_for_the_desktop_goes_to_the_corner() {
        let (_english, sh) = (crate::render::english(), shared());
        let (mut ctx, mut st) = screen(1536.4, 864.0);
        let before = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.order.push(Island::ShowDesktop);
        let mut after = islands(&st, &sh, &mut ctx, None);
        let (i, r) = after.pop().unwrap();
        assert_eq!((i, r.w, r.h), (Island::ShowDesktop, bar::H, bar::H));
        assert!((ctx.w - MARGIN - 1.0..=ctx.w - MARGIN).contains(&r.right()));
        assert_eq!(after, before, "the others do not make room for it");
        // It gives way to a panel that needs its place.
        for (w, stays) in [(300.0, true), (1500.0, false)] {
            let v = islands(&st, &sh, &mut ctx, Some((Island::Pill, (w, 500.0))));
            assert_eq!(v.iter().any(|(i, _)| *i == Island::ShowDesktop), stays);
        }
        // Anywhere else, and without room to stand apart, it is one of the row.
        st.cfg.bar.order.rotate_right(1);
        let v = islands(&st, &sh, &mut ctx, None);
        assert_eq!((v[0].0, v[0].1.right() + GAP), (Island::ShowDesktop, v[1].1.x));
        st.cfg.bar.order.rotate_left(1);
        let w = before.last().unwrap().1.right() - before[0].1.x + 2.0 * MARGIN + GAP + bar::H;
        let v = islands(&st, &sh, &mut screen(w, 864.0).0, None);
        assert_eq!(v[v.len() - 2].1.right() + GAP, v[v.len() - 1].1.x);
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let (_english, sh) = (crate::render::english(), shared());
        let mut st = screen(0.0, 0.0).1;
        // One that may stand apart from the row has a test of its own.
        st.cfg.bar.order = Island::ALL.iter().copied().filter(|i| *i != Island::ShowDesktop).collect();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn the_space_between_the_islands_is_what_was_asked_for() {
        use smooth_core::config::Share;
        let (_english, sh) = (crate::render::english(), shared());
        for edge in [Edge::Bottom, Edge::Left] {
            let (mut ctx, mut st) = screen(2560.0, 1440.0);
            st.cfg.bar.edge = edge;
            st.cfg.bar.put(Island::Memory, Stand::Start, None);
            st.cfg.bar.put(Island::Status, Stand::End, None);
            let mut gaps = |gap: f32, share| {
                (st.cfg.bar.gap, st.cfg.bar.share) = (gap, share);
                let v = islands(&st, &sh, &mut ctx, None);
                v.windows(2).map(|w| if edge.upright() { w[1].1.y - w[0].1.bottom() } else { w[1].1.x - w[0].1.right() }).collect::<Vec<_>>()
            };
            let even = gaps(8.0, Share::Even);
            assert!(even.len() > 3 && even.iter().all(|g| (g - even[0]).abs() <= 1.0) && even[0] > 30.0, "{even:?}");
            let wide = gaps(24.0, Share::Balanced);
            assert_eq!(wide.iter().filter(|g| **g == 24.0).count(), wide.len() - 2, "{wide:?}");
            assert!((wide[0] - wide[wide.len() - 1]).abs() <= 1.0, "{wide:?}");
        }
        // Where there is no room, wide gaps go before islands do.
        let mut st = screen(0.0, 0.0).1;
        let mut seen = |gap| {
            st.cfg.bar.gap = gap;
            let v = islands(&st, &sh, &mut screen(1000.0, 800.0).0, None);
            assert!(v[0].1.x >= MARGIN - 1.0 && v[v.len() - 1].1.right() <= 1000.0 - MARGIN + 1.0);
            v.len()
        };
        assert_eq!(seen(60.0), seen(8.0));
    }
    #[test]
    fn folding_keeps_the_right_edge() {
        let (ctx, _) = screen(1920.0, 1080.0);
        let (open, small) = ((344.0, 480.0), (58.0, 58.0));
        let (a, b) = (hang(ctx, (1800.0, 200.0), open), hang(ctx, (1800.0, 200.0), small));
        assert_eq!((a.right(), a.y), (1800.0, 200.0));
        assert_eq!((b.right(), b.y), (1800.0, 200.0));
        // Unfolded in a corner it stays on the screen, and it goes back to that corner.
        let low = (60.0, 1070.0);
        let r = hang(ctx, low, open);
        assert!(r.x >= MARGIN && r.bottom() <= 1080.0 - MARGIN);
        assert_eq!(hang(ctx, low, small), hang(ctx, (small.0 + MARGIN, 1080.0 - MARGIN - small.1), small));
        // A screen that is too small for it shows its beginning.
        assert_eq!(hang(screen(300.0, 200.0).0, (290.0, 50.0), open).y, MARGIN);
    }
    #[test]
    fn at_a_side_the_islands_stand_above_each_other() {
        let (_english, sh) = (crate::render::english(), shared());
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (2560.0, 1440.0)] {
            for edge in [Edge::Left, Edge::Right] {
                for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                    let (mut ctx, mut st) = screen(w, h);
                    st.cfg.bar.edge = edge;
                    st.cfg.bar.order = Island::ALL.to_vec();
                    let v = islands(&st, &sh, &mut ctx, grown);
                    for must in [Island::Pill, Island::Status, Island::Apps].iter().filter(|_| grown.is_none()) {
                        assert!(v.iter().any(|i| i.0 == *must), "{must:?} on {w}x{h}");
                    }
                    for (i, r) in &v {
                        assert!(r.x >= 0.0 && r.right() <= w && r.y >= MARGIN - 1.0 && r.bottom() <= h - MARGIN + 1.0, "{i:?} {r:?} on {w}x{h}");
                        assert_eq!(if edge == Edge::Left { r.x } else { w - r.right() }, MARGIN, "{i:?} touches the edge");
                        assert_eq!((r.w, r.h), grown.filter(|g| g.0 == *i).map_or((side::W, r.h), |g| g.1));
                    }
                    assert!(v.windows(2).all(|p| p[1].1.y >= p[0].1.bottom() + GAP - 0.01), "{v:?}");
                }
            }
        }
    }
    #[test]
    fn what_the_pill_says_is_read_where_the_pill_stands() {
        use crate::state::{To, Toast};
        use smooth_core::config::Share;
        let (_english, sh) = (crate::render::english(), shared());
        for edge in [Edge::Bottom, Edge::Left] {
            for (share, all) in [Share::Middle, Share::Balanced, Share::Even].into_iter().flat_map(|s| [(s, false), (s, true)]) {
                let mut seen = vec![];
                for (stand, before) in [(Stand::Start, None), (Stand::Middle, Some(Island::Status)), (Stand::Middle, None), (Stand::End, None)] {
                    let (mut ctx, mut st) = screen(1920.0, 1080.0);
                    (st.cfg.bar.edge, st.cfg.bar.share) = (edge, share);
                    if all {
                        st.cfg.bar.order = Island::ALL.to_vec();
                    }
                    st.cfg.bar.put(Island::Pill, stand, before);
                    let mut pill = |st: &State| islands(st, &sh, &mut ctx, None).into_iter().find(|i| i.0 == Island::Pill).unwrap().1;
                    let quiet = pill(&st);
                    let note = smooth_platform::notify::Note {
                        title: "Dinner".into(),
                        body: "Are you coming at eight? There is still a chair for you".into(),
                        ..crate::render::demo(true, None, None).notes[0].clone()
                    };
                    st.toast = Some(Toast { note, until: std::time::Instant::now() + std::time::Duration::from_secs(60), to: To::Sender });
                    let says = pill(&st);
                    assert!(says.w > quiet.w);
                    let (at, r) = if edge.upright() { (quiet.cy(), (says.y, says.bottom())) } else { (quiet.cx(), (says.x, says.right())) };
                    assert!(r.0 <= at && at <= r.1, "{edge:?} {share:?} {all} {stand:?}: {quiet:?} became {says:?}");
                    seen.push(edge.along(says.cx(), says.cy()));
                }
                assert!(seen.windows(2).all(|p| p[0] <= p[1]) && seen[0] < seen[3], "{edge:?} {share:?}: {seen:?}");
            }
        }
    }
    #[test]
    fn islands_can_stand_at_the_ends() {
        let (_english, sh) = (crate::render::english(), shared());
        let (mut ctx, mut st) = screen(2560.0, 1440.0);
        let find = |v: &[(Island, Rect)], i| v.iter().find(|x| x.0 == i).unwrap().1;
        st.cfg.bar.put(Island::Memory, Stand::Start, None);
        st.cfg.bar.put(Island::Status, Stand::End, None);
        let v = islands(&st, &sh, &mut ctx, None);
        assert_eq!(find(&v, Island::Memory).x, MARGIN);
        assert!((find(&v, Island::Status).right() - (2560.0 - MARGIN)).abs() <= 1.0);
        // Their panels open there too, and the middle stays where it is.
        let open = islands(&st, &sh, &mut ctx, Some((Island::Status, (384.0, 500.0))));
        assert_eq!((find(&open, Island::Status).right(), find(&open, Island::Pill)), (find(&v, Island::Status).right(), find(&v, Island::Pill)));
        st.cfg.bar.edge = Edge::Left;
        let v = islands(&st, &sh, &mut ctx, None);
        assert_eq!(find(&v, Island::Memory).y, MARGIN);
        assert!((find(&v, Island::Status).bottom() - (1440.0 - MARGIN)).abs() <= 1.0);
    }
    #[test]
    fn a_window_has_no_bar_to_keep_clear() {
        let (ctx, _) = screen(900.0, 600.0);
        // Down there would be the bar of a screen, and the menu is to be at the pointer all the same.
        let r = beside(ctx, rect(300.0, 590.0, 0.0, 0.0), (200.0, 100.0), true);
        assert_eq!((r.x, r.bottom()), (300.0, 590.0));
        assert_eq!(beside(ctx, rect(300.0, 40.0, 0.0, 0.0), (200.0, 100.0), true).y, 40.0);
        let button = rect(400.0, 5.0, 30.0, 30.0);
        assert!(beside(ctx, button, (80.0, 30.0), false).y >= button.bottom(), "no room above");
        assert!(beside(ctx, button.offset(0.0, 300.0), (80.0, 30.0), false).bottom() <= 305.0);
        for x in [0.0, 450.0, 899.0] {
            for y in [0.0, 300.0, 599.0] {
                for menu in [true, false] {
                    let r = beside(ctx, rect(x, y, 20.0, 20.0), (200.0, 150.0), menu);
                    assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() <= ctx.h - MARGIN, "{r:?}");
                }
            }
        }
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
        for (edge, x) in [(Edge::Left, 20.0), (Edge::Right, 1346.0)] {
            let mut st = screen(0.0, 0.0).1;
            st.cfg.bar.edge = edge;
            for y in [0.0, 400.0, 768.0] {
                let clear = |r: Rect| if edge == Edge::Left { r.x >= MARGIN + side::W } else { r.right() <= ctx.w - MARGIN - side::W };
                for r in [at(&st, ctx, x, y, (200.0, 300.0)), above(&st, ctx, rect(x - 10.0, y, 20.0, 20.0), (400.0, 600.0), 9.0)] {
                    assert!(clear(r) && r.y >= MARGIN && r.bottom() <= ctx.h - MARGIN, "{edge:?} {r:?}");
                }
            }
        }
    }
    fn find(v: &[(Island, Rect)], i: Island) -> Rect {
        v.iter().find(|x| x.0 == i).unwrap_or_else(|| panic!("{i:?} is not there")).1
    }
    fn apart(v: &[(Island, Rect)]) {
        for (n, a) in v.iter().enumerate() {
            for b in &v[n + 1..] {
                let (r, q) = (a.1, b.1);
                assert!(r.right() <= q.x + 0.6 || q.right() <= r.x + 0.6 || r.bottom() <= q.y + 0.6 || q.bottom() <= r.y + 0.6, "{a:?} is over {b:?}");
            }
        }
    }
    #[test]
    fn islands_stand_over_each_other() {
        let (_english, sh) = (crate::render::english(), shared());
        for edge in Edge::ALL.iter().copied() {
            let (mut ctx, mut st) = screen(1920.0, 1080.0);
            st.cfg.bar.edge = edge;
            let flat = islands(&st, &sh, &mut ctx, None);
            let one = strip(&st);
            st.cfg.bar.stack(Island::Cpu, Island::Memory, 1);
            st.cfg.bar.stack(Island::Disk, Island::Memory, 2);
            st.cfg.bar.stack(Island::Ai, Island::Pill, 1);
            let v = islands(&st, &sh, &mut ctx, None);
            assert_eq!(v.len(), flat.len(), "{edge:?}");
            apart(&v);
            assert_eq!(strip(&st), one + 2.0 * pitch(edge));
            let deep = |i| {
                let r = find(&v, i);
                (edge.depth((r.cx(), r.cy()), (ctx.w, ctx.h)), edge.along(r.cx(), r.cy()))
            };
            let (low, mid, high) = (deep(Island::Memory), deep(Island::Cpu), deep(Island::Disk));
            assert_eq!((mid.0 - low.0, high.0 - mid.0), (pitch(edge), pitch(edge)), "{edge:?}");
            assert!((low.1 - mid.1).abs() <= 1.0 && (low.1 - high.1).abs() <= 1.0, "right over each other");
            // They leave the room along the bar to others.
            let long = |v: &[(Island, Rect)]| v.iter().map(|i| edge.along(i.1.right(), i.1.bottom())).fold(0.0, f32::max) - v.iter().map(|i| edge.along(i.1.x, i.1.y)).fold(f32::MAX, f32::min);
            assert!(long(&v) < long(&flat) - 200.0 || edge.upright());
            for (_, r) in &v {
                assert!(r.x >= MARGIN - 0.6 && r.y >= MARGIN - 0.6 && r.right() <= ctx.w - MARGIN + 0.6 && r.bottom() <= ctx.h - MARGIN + 0.6);
                // Everything that opens keeps clear of all of them.
                let p = popover(&st, ctx, *r, (400.0, 500.0));
                assert!(v.iter().all(|i| edge.depth((p.cx(), p.cy()), (ctx.w, ctx.h)) > edge.depth((i.1.cx(), i.1.cy()), (ctx.w, ctx.h))));
            }
            apart(&[(Island::Github, popover(&st, ctx, find(&v, Island::Status), (400.0, 500.0)))].into_iter().chain(v.iter().copied()).collect::<Vec<_>>());
        }
    }
    #[test]
    fn a_panel_takes_the_place_of_those_over_it() {
        let (_english, sh) = (crate::render::english(), shared());
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.stack(Island::Cpu, Island::Status, 1);
        st.cfg.bar.stack(Island::Memory, Island::Disk, 1);
        let s = (384.0, 500.0);
        let v = islands(&st, &sh, &mut ctx, Some((Island::Status, s)));
        assert!(!v.iter().any(|i| i.0 == Island::Cpu) && find(&v, Island::Memory).y < find(&v, Island::Disk).y);
        assert_eq!((find(&v, Island::Status).w, find(&v, Island::Status).h, find(&v, Island::Status).bottom()), (s.0, s.1, 1080.0 - MARGIN - 3.0));
        apart(&v);
        // From the upper row it opens above the one below.
        st.cfg.bar.stack(Island::Status, Island::Cpu, 1);
        let v = islands(&st, &sh, &mut ctx, Some((Island::Status, s)));
        assert!(find(&v, Island::Status).bottom() < find(&v, Island::Cpu).y);
        apart(&v);
    }
    #[test]
    fn a_tight_bar_with_rows_still_has_what_matters() {
        let (_english, sh) = (crate::render::english(), shared());
        for w in [500.0, 700.0, 900.0, 1366.0] {
            let (mut ctx, mut st) = screen(w, 800.0);
            st.cfg.bar.order = Island::ALL.to_vec();
            for (n, i) in [Island::Cpu, Island::Gpu, Island::Disk, Island::Apps, Island::Search].into_iter().enumerate() {
                st.cfg.bar.stack(i, [Island::Status, Island::Pill][n % 2], 1);
            }
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status, Island::Apps] {
                find(&v, must);
            }
            apart(&v);
            assert!(w < 700.0 || v.iter().all(|i| i.1.x >= 0.0 && i.1.right() <= w), "{w}: {v:?}");
        }
    }
    /// Every way an island can be held: what comes of it is what is seen under the pointer, and holding it still changes nothing more.
    #[test]
    fn a_held_island_goes_where_it_is_held() {
        let (_english, sh) = (crate::render::english(), shared());
        for edge in Edge::ALL.iter().copied() {
            let (mut ctx, mut st) = screen(1920.0, 1080.0);
            st.cfg.bar.edge = edge;
            let start = st.cfg.bar.clone();
            let up = |(x, y): (f32, f32), by: f32| match edge {
                Edge::Bottom => (x, y - by),
                Edge::Top => (x, y + by),
                Edge::Left => (x + by, y),
                Edge::Right => (x - by, y),
            };
            // Taken once and held at each of these points.
            let drag = |st: &mut State, ctx: &mut Ctx, i: Island, path: &[(f32, f32)]| {
                let (was, v) = (st.cfg.bar.clone(), islands(st, &sh, ctx, None));
                for at in path {
                    if let Some(bar) = dropped(&was, *ctx, &v, i, *at) {
                        st.cfg.bar = bar;
                    }
                }
            };
            // Held where it is, it stays.
            for (i, r) in islands(&st, &sh, &mut ctx, None) {
                drag(&mut st, &mut ctx, i, &[(r.cx() + 2.0, r.cy() - 2.0)]);
                assert_eq!(st.cfg.bar, start, "{edge:?} {i:?}");
            }
            // Lifted, and then over a neighbour: that one waits for it. One of about its size also when it comes straight from its place.
            let v = islands(&st, &sh, &mut ctx, None);
            for n in 1..v.len() {
                for ((i, a), (k, b)) in [(v[n - 1], v[n]), (v[n], v[n - 1])] {
                    st.cfg.bar = start.clone();
                    let (from, lifted, to) = ((a.cx(), a.cy()), up((a.cx(), a.cy()), pitch(edge)), up((b.cx(), b.cy()), pitch(edge)));
                    let mut path = vec![from, lifted, to];
                    if [i, k].iter().all(|i| [Island::Cpu, Island::Memory].contains(i)) {
                        path.remove(1);
                    }
                    let way = path.iter().zip(&path[1..]).flat_map(|(p, q)| (1..=12).map(|t| t as f32 / 12.0).map(move |t| (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t)));
                    drag(&mut st, &mut ctx, i, &way.collect::<Vec<_>>());
                    assert_eq!(st.cfg.bar.column(k), [k, i], "{edge:?}: {i:?} straight over {k:?}");
                }
            }
            st.cfg.bar = start.clone();
            // From one place that is shared right into the next.
            st.cfg.bar.stack(Island::Cpu, Island::Memory, 1);
            for k in [Island::Pill, Island::Disk, Island::Status, Island::Memory] {
                let r = find(&islands(&st, &sh, &mut ctx, None), k);
                drag(&mut st, &mut ctx, Island::Cpu, &[up((r.cx(), r.cy()), pitch(edge))]);
                assert_eq!(st.cfg.bar.column(k), [k, Island::Cpu], "{edge:?}");
            }
            st.cfg.bar = start.clone();
            // Over any other one, it goes over that one and stays there.
            for (i, _) in islands(&st, &sh, &mut ctx, None) {
                for (k, r) in islands(&st, &sh, &mut ctx, None).into_iter().filter(|x| x.0 != i) {
                    st.cfg.bar = start.clone();
                    let at = up((r.cx(), r.cy()), pitch(edge));
                    drag(&mut st, &mut ctx, i, &[at]);
                    assert_eq!(st.cfg.bar.column(k), [k, i], "{edge:?}: {i:?} over {k:?}");
                    let stacked = st.cfg.bar.clone();
                    let r = find(&islands(&st, &sh, &mut ctx, None), i);
                    drag(&mut st, &mut ctx, i, &[(r.cx(), r.cy())]);
                    assert_eq!(st.cfg.bar, stacked, "{edge:?}: {i:?} over {k:?} and taken again");
                    // Down to the edge there: it goes under it.
                    let v = islands(&st, &sh, &mut ctx, None);
                    let r = find(&v, k);
                    drag(&mut st, &mut ctx, i, &[(r.cx(), r.cy())]);
                    assert_eq!(st.cfg.bar.column(k), [i, k]);
                    // And away to the side: it stands alone again.
                    let far = if edge.upright() { (r.cx(), 1080.0) } else { (1920.0, r.cy()) };
                    drag(&mut st, &mut ctx, i, &[far]);
                    assert_eq!((st.cfg.bar.rows(), st.cfg.bar.order.len()), (1, start.order.len()));
                }
                st.cfg.bar = start.clone();
            }
        }
    }
    /// On a bar arranged by hand it does not matter who opens or closes an app: only who is in the way moves.
    #[test]
    fn nobody_moves_because_of_an_app() {
        let (gfx, _studio) = crate::render::studio();
        let sh = &gfx.shared;
        for edge in [Edge::Bottom, Edge::Left] {
            let mut ctx = Ctx { apps: 0, monitor: 0, w: 2560.0, h: 2160.0 };
            let mut st = crate::render::demo(true, None, None);
            (st.code, st.cfg.bar.edge) = (None, edge);
            let v = islands(&st, sh, &mut ctx, None);
            let q = find(&v, Island::Memory);
            st.cfg.bar = dropped(&st.cfg.bar.clone(), ctx, &v, Island::Memory, if edge.upright() { (q.cx(), 200.0) } else { (300.0, q.cy()) }).unwrap();
            let start = st.cfg.bar.clone();
            let was = islands(&st, sh, &mut ctx, None);
            let all = st.tasks.clone();
            let moved = |st: &State, ctx: &mut Ctx| {
                let now = islands(st, sh, ctx, None);
                apart(&now);
                assert_eq!(now.len(), was.len(), "{edge:?}");
                let at = |v: &[(Island, Rect)], i| edge.along(find(v, i).x, find(v, i).y);
                was.iter().map(|x| x.0).filter(|i| *i != Island::Apps && (at(&now, *i) - at(&was, *i)).abs() > 1.0).collect::<Vec<_>>()
            };
            for n in (1..all.len()).rev() {
                st.tasks.truncate(n);
                assert!(moved(&st, &mut ctx).is_empty(), "{edge:?}: {n} apps left");
            }
            // More of them than ever: those behind them step aside, and are back when they have gone.
            st.tasks = all.iter().chain(&all).cloned().collect();
            let aside = moved(&st, &mut ctx);
            assert!(!aside.iter().any(|i| [Island::Pill, Island::Status, Island::Memory].contains(i)), "{edge:?}: {aside:?}");
            st.tasks = all;
            assert!(moved(&st, &mut ctx).is_empty() && st.cfg.bar == start);
            // Where the bar has just been turned, or nobody has moved anything yet, the same holds from then on.
            st.cfg.bar.edge = if edge.upright() { Edge::Bottom } else { Edge::Left };
            let v = islands(&st, sh, &mut ctx, None);
            st.cfg.bar = noted(&st, sh, ctx).unwrap();
            assert_eq!((islands(&st, sh, &mut ctx, None), noted(&st, sh, ctx)), (v, None));
            st.cfg.bar.edge = edge;
            assert_eq!(islands(&st, sh, &mut ctx, None), was, "and back");
        }
    }
    /// On a bar that is full, moving somebody makes nobody else go.
    #[test]
    fn moving_somebody_on_a_full_bar_makes_nobody_go() {
        let (gfx, _studio) = crate::render::studio();
        let sh = &gfx.shared;
        for (w, h) in [(1366.0, 768.0), (1536.0, 864.0)] {
            for edge in Edge::ALL.iter().copied() {
                let mut ctx = Ctx { apps: 0, monitor: 0, w, h };
                let mut st = crate::render::demo(true, None, None);
                (st.code, st.cfg.bar.edge) = (None, edge);
                let who = |st: &State, ctx: &mut Ctx| {
                    let mut v: Vec<Island> = islands(st, sh, ctx, None).iter().map(|x| x.0).collect();
                    v.sort();
                    v
                };
                let mut all = who(&st, &mut ctx);
                for turn in 0..30 {
                    let v = islands(&st, sh, &mut ctx, None);
                    let (i, r) = v[turn * 7 % v.len()];
                    let to = [0.1, 0.85, 0.5, 0.3, 0.97, 0.66, 0.02][turn % 7] * edge.along(w, h);
                    if let Some(b) = dropped(&st.cfg.bar.clone(), ctx, &v, i, if edge.upright() { (r.cx(), to) } else { (to, r.cy()) }) {
                        st.cfg.bar = b;
                    }
                    apart(&islands(&st, sh, &mut ctx, None));
                    // Somebody small may find room now.
                    let now = who(&st, &mut ctx);
                    assert!(all.iter().all(|i| now.contains(i)), "{w} {edge:?}: {i:?} to {to}: {now:?} of {all:?}");
                    all = now;
                }
            }
        }
    }
    /// What somebody puts into an empty part of the bar stays exactly there, and so does everything else.
    #[test]
    fn an_island_stays_where_it_is_put() {
        let (_english, sh) = (crate::render::english(), shared());
        for edge in Edge::ALL.iter().copied() {
            let (mut ctx, mut st) = screen(2560.0, 2160.0);
            st.cfg.bar.edge = edge;
            let length = edge.along(ctx.w, ctx.h);
            let mid = |r: Rect| edge.along(r.cx(), r.cy());
            // One after the other to somewhere in the open, on both sides of the row, and never nearer to anybody than to the place meant.
            for (i, part) in [(Island::Memory, 0.05), (Island::Cpu, 0.96), (Island::Memory, 0.09)] {
                let (was, v) = (st.cfg.bar.clone(), islands(&st, &sh, &mut ctx, None));
                let r = find(&v, i);
                let to = length * part;
                let at = if edge.upright() { (r.cx(), to) } else { (to, r.cy()) };
                st.cfg.bar = dropped(&was, ctx, &v, i, at).unwrap();
                let now = islands(&st, &sh, &mut ctx, None);
                assert!((mid(find(&now, i)) - to).abs() <= 2.0, "{edge:?} {i:?}: {} and not {to}", mid(find(&now, i)));
                for (k, r) in v.iter().filter(|x| x.0 != i) {
                    assert!((mid(*r) - mid(find(&now, *k))).abs() <= 2.0, "{edge:?}: {k:?} has moved for {i:?}");
                }
                apart(&now);
            }
            // Past somebody and back again in one go: all as it was, only by hand now.
            let (was, v) = (st.cfg.bar.clone(), islands(&st, &sh, &mut ctx, None));
            let (a, b) = (find(&v, Island::Pill), find(&v, Island::Apps));
            assert!(dropped(&was, ctx, &v, Island::Pill, (b.cx(), b.cy())).is_some_and(|b| b != was));
            assert_eq!(dropped(&was, ctx, &v, Island::Pill, (a.cx(), a.cy())), Some(was));
        }
    }
    #[test]
    fn an_island_is_as_long_as_it_is_pulled() {
        let (gfx, _studio) = crate::render::studio();
        let sh = &gfx.shared;
        let mut st = crate::render::demo(true, None, None);
        st.code = None;
        for (edge, share) in [(Edge::Bottom, Share::Free), (Edge::Bottom, Share::Middle), (Edge::Left, Share::Free)] {
            let mut ctx = Ctx { apps: 0, monitor: 0, w: 2560.0, h: 1440.0 };
            st.cfg.bar.arrange_again();
            st.cfg.bar.edge = edge;
            st.cfg.bar.share_room(share);
            let along = |r: Rect| if edge.upright() { (r.y, r.bottom()) } else { (r.x, r.right()) };
            for i in st.cfg.bar.order.clone() {
                let start = st.cfg.bar.clone();
                let v = islands(&st, sh, &mut ctx, None);
                let was = along(find(&v, i));
                let lengths = bar::lengths(&st, sh, ctx, i).unwrap();
                assert!(lengths.0 <= was.1 - was.0 && lengths.1 == was.1 - was.0, "{edge:?} {i:?} {lengths:?} {was:?}");
                for (far, by) in [(true, 60.0), (false, -60.0)] {
                    st.cfg.bar = pulled(&start, ctx, &v, i, far, by, lengths).unwrap();
                    let now = along(find(&islands(&st, sh, &mut ctx, None), i));
                    let (end, other) = if far { (now.1 - was.1, now.0 - was.0) } else { (now.0 - was.0, now.1 - was.1) };
                    assert!((end - by).abs() <= 2.0, "{edge:?} {share:?} {i:?}: the end goes with the hand, not {end} for {by}");
                    assert!(share != Share::Free || other.abs() <= 2.0, "{edge:?} {i:?}: the other end stays, and has moved by {other}");
                }
                // As short as can be, and far too long: still on the bar, and nobody lies on another one.
                for by in [-3000.0, 3000.0] {
                    st.cfg.bar = pulled(&start, ctx, &v, i, true, by, lengths).unwrap();
                    let all = islands(&st, sh, &mut ctx, None);
                    apart(&all);
                    let r = along(find(&all, i));
                    assert!(if by < 0.0 { r.1 - r.0 <= was.1 - was.0 } else { r.1 - r.0 > was.1 - was.0 + 100.0 }, "{edge:?} {i:?} {r:?}");
                    assert_eq!(all.len(), v.len(), "{edge:?} {i:?}: nobody has to go");
                    ctx.apps = 0;
                }
                // Back to about what it was: no length of its own any more.
                islands(&st, sh, &mut ctx, None);
                st.cfg.bar = pulled(&start, ctx, &v, i, true, 1.5, lengths).unwrap();
                assert_eq!(st.cfg.bar.length(i), None);
                st.cfg.bar = start;
            }
            // Fewer apps are seen on less room; the others are behind the three dots.
            islands(&st, sh, &mut ctx, None);
            let all = ctx.apps;
            st.cfg.bar.stretch(Island::Apps, Some(10.0 + 4.0 * bar::SLOT));
            islands(&st, sh, &mut ctx, None);
            assert!(all > 3 && ctx.apps == 2, "{all} and {}", ctx.apps);
            // On a small screen nobody has to go because of somebody who is longer than need be.
            st.cfg.bar.arrange_again();
            st.cfg.bar.edge = edge;
            st.cfg.bar.share_room(share);
            let mut small = Ctx { w: 1200.0, h: 1000.0, ..ctx };
            let there = islands(&st, sh, &mut small, None).len();
            st.cfg.bar.stretch(Island::Pill, Some(900.0));
            assert_eq!(islands(&st, sh, &mut small, None).len(), there);
        }
    }
}
