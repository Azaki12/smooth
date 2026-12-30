//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::{bar, side};
use smooth_compose::painter::Shared;
use smooth_core::config::{Bar, Edge, Island, Stand};
use smooth_core::i18n::backwards;
use smooth_core::layout::{fit_apps, grow, over, row_at, settle, spread, Item, Placed, Room};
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
    // Who shares a place is in one of these, from the edge of the screen on.
    let item = |i: Island| Item { kind: i, w: if i == Island::Apps { 0.0 } else { turned(bar::size(st, sh, *ctx, i)).0 } };
    let mut columns: Vec<Vec<Item<Island>>> = st.cfg.bar.columns().into_iter().map(|c| c.into_iter().map(item).collect()).collect();
    // Keep the user's position in the order even when all favourite apps are closed.
    columns.iter_mut().for_each(|c| c.retain(|i| i.kind != Island::Tray || i.w > 0.0));
    columns.retain(|c| !c.is_empty());
    let long = |c: &[Item<Island>]| c.iter().map(|i| i.w).fold(0.0, f32::max);
    let has = |c: &[Item<Island>], i: Island| c.iter().any(|x| x.kind == i);
    // The apps take what the others leave.
    let n = st.tasks_on(ctx.monitor).len();
    loop {
        let others: f32 = columns.iter().filter(|c| !has(c, Island::Apps)).map(|c| long(c) + least).sum();
        let beside = columns.iter().find(|c| has(c, Island::Apps)).map_or(0.0, |c| long(c));
        let (one, left) = (10.0 + bar::SLOT, all - MARGIN * 2.0 - others);
        ctx.apps = fit_apps(n, bar::SLOT, one, left);
        if ctx.apps >= n.min(4) && left >= one.max(beside) {
            break;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the pill go first.
        let far = |i: &Item<Island>| order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid);
        // Of those that share a place only the widest makes room by going.
        let widest = |c: &Vec<Item<Island>>| c.iter().filter(|i| !i.kind.fixed()).max_by(|a, b| a.w.total_cmp(&b.w)).copied();
        let Some(out) = columns.iter().filter_map(widest).max_by_key(far).map(|i| i.kind) else { break };
        columns.iter_mut().for_each(|c| c.retain(|i| i.kind != out));
        columns.retain(|c| !c.is_empty());
    }
    for i in columns.iter_mut().flatten().filter(|i| i.kind == Island::Apps) {
        i.w = turned(bar::size(st, sh, *ctx, Island::Apps)).0;
    }
    let as_one = |(n, c): (usize, &Vec<Item<Island>>)| (Item { kind: n, w: long(c) }, st.cfg.bar.stand(c[0].kind));
    let mut placed = spread(&columns.iter().enumerate().map(as_one).collect::<Vec<_>>(), room);
    if let Some((i, n, s)) = grown.and_then(|(i, s)| Some((i, columns.iter().position(|c| has(c, i))?, s))) {
        // There is a panel now where the ones over it were.
        let c = &mut columns[n];
        c.truncate(c.iter().position(|x| x.kind == i).unwrap_or(0) + 1);
        c.iter_mut().filter(|x| x.kind == i).for_each(|x| x.w = turned(s).0);
        // A panel stays over its island, and one from the side opens away from the pill.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match (st.cfg.bar.stand(i), at.cmp(&mid)) {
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
        let side = match st.cfg.bar.stand(columns[p.kind][0].kind) {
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

/// Where an island belongs that is dragged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seat {
    /// By itself in a part of the bar, before another one or behind all of them.
    Alone(Stand, Option<Island>),
    /// In the place of that one, with so many between it and the edge of the screen.
    With(Island, usize),
}
/// `all`: the bar as it is, with island `i`, whose middle is held at `at`.
pub fn seat(st: &State, ctx: Ctx, all: &[(Island, Rect)], i: Island, at: (f32, f32)) -> Option<Seat> {
    let (bar, edge) = (&st.cfg.bar, st.cfg.bar.edge);
    let all: Vec<(Island, Rect)> = all.iter().map(|(i, r)| (*i, mirrored(edge, ctx, *r))).collect();
    let span = |r: Rect| if edge.upright() { (r.y, r.bottom()) } else { (r.x, r.right()) };
    let own = all.iter().find(|x| x.0 == i)?.1;
    let w = span(own).1 - span(own).0;
    let column = bar.column(i);
    // The places of the others: who is there, from where to where.
    let mut others: Vec<(Vec<Island>, (f32, f32))> = vec![];
    let mut next = None;
    for (k, r) in all.iter().filter(|x| x.0 != i) {
        match others.last_mut().filter(|o| bar.column(*k).contains(&o.0[0])) {
            Some((there, (from, to))) => {
                there.push(*k);
                (*from, *to) = (from.min(span(*r).0), to.max(span(*r).1));
            }
            None => others.push((vec![*k], span(*r))),
        }
        // Right behind it, or with it.
        if next.is_none() && (column.contains(k) || span(*r).0 >= span(own).1) {
            next = Some(others.len() - 1);
        }
    }
    let mates = others.iter().position(|o| column.contains(&o.0[0]));
    let deep = row(edge, ctx, at);
    // Well above the others it is meant to go on one of them. With one it already shares a place with, it can go below as well.
    let raised = mates.is_none() && deep > 0.4;
    let row = if raised { row_at(deep, 1) } else { row_at(deep, column.iter().position(|c| *c == i).unwrap_or(0)) };
    let along = self::along(edge, ctx, at);
    let places: Vec<(f32, f32)> = others.iter().map(|o| ((o.1 .0 + o.1 .1) / 2.0, o.1 .1 - o.1 .0)).collect();
    if let Some(n) = over(&places, mates, along, w, bar.gap).filter(|n| row > 0 || Some(*n) == mates) {
        let there = &others[n].0;
        return Some(Seat::With(there[0], row.min(there.len())));
    }
    let stand = bar.stand(i);
    let row: Vec<_> = others.iter().map(|(who, (from, to))| (Item { kind: who[0], w: to - from }, bar.stand(who[0]))).collect();
    let now = (stand, next.map(|n| row[n]).filter(|n| n.1 == stand).map(|n| n.0.kind));
    // On the way there nobody steps aside.
    if raised && places.iter().any(|c| (along - c.0).abs() < (c.1 + w) / 2.0) {
        return Some(Seat::Alone(now.0, now.1));
    }
    let (stand, before) = settle(&row, Item { kind: i, w }, now, along, room(st, ctx));
    Some(Seat::Alone(stand, before))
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
            for (i, r) in there.iter().filter(|x| !st.cfg.bar.column(x.0).contains(&Island::ShowDesktop)) {
                if let Some(Seat::Alone(stand, before)) = seat(&st, ctx, &there, *i, (r.cx(), r.cy())) {
                    let mut bar = st.cfg.bar.clone();
                    bar.put(*i, stand, before);
                    assert_eq!(bar.order, st.cfg.bar.order, "{edge:?} {i:?}");
                }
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
            let hold = |st: &mut State, ctx: &mut Ctx, i: Island, at: (f32, f32)| {
                let v = islands(st, &sh, ctx, None);
                match seat(st, *ctx, &v, i, at).unwrap() {
                    Seat::Alone(stand, before) => st.cfg.bar.put(i, stand, before),
                    Seat::With(who, n) => st.cfg.bar.stack(i, who, n),
                }
            };
            // Held where it is, it stays.
            for (i, r) in islands(&st, &sh, &mut ctx, None) {
                hold(&mut st, &mut ctx, i, (r.cx(), r.cy()));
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
                    for (p, q) in path.iter().zip(&path[1..]) {
                        for t in (1..=12).map(|t| t as f32 / 12.0) {
                            hold(&mut st, &mut ctx, i, (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t));
                        }
                    }
                    assert_eq!(st.cfg.bar.column(k), [k, i], "{edge:?}: {i:?} straight over {k:?}");
                }
            }
            st.cfg.bar = start.clone();
            // From one place that is shared right into the next.
            st.cfg.bar.stack(Island::Cpu, Island::Memory, 1);
            for k in [Island::Pill, Island::Disk, Island::Status, Island::Memory] {
                let r = find(&islands(&st, &sh, &mut ctx, None), k);
                hold(&mut st, &mut ctx, Island::Cpu, up((r.cx(), r.cy()), pitch(edge)));
                assert_eq!(st.cfg.bar.column(k), [k, Island::Cpu], "{edge:?}");
            }
            st.cfg.bar = start.clone();
            // Over any other one, it goes over that one and stays there.
            for (i, _) in islands(&st, &sh, &mut ctx, None) {
                for (k, r) in islands(&st, &sh, &mut ctx, None).into_iter().filter(|x| x.0 != i) {
                    st.cfg.bar = start.clone();
                    let at = up((r.cx(), r.cy()), pitch(edge));
                    for _ in 0..3 {
                        hold(&mut st, &mut ctx, i, at);
                        assert_eq!(st.cfg.bar.column(k), [k, i], "{edge:?}: {i:?} over {k:?}");
                    }
                    // Down to the edge there: it goes under it.
                    let v = islands(&st, &sh, &mut ctx, None);
                    let r = find(&v, k);
                    hold(&mut st, &mut ctx, i, (r.cx(), r.cy()));
                    assert_eq!(st.cfg.bar.column(k), [i, k]);
                    // And away to the side: it stands alone again.
                    let far = if edge.upright() { (r.cx(), 1080.0) } else { (1920.0, r.cy()) };
                    for _ in 0..3 {
                        hold(&mut st, &mut ctx, i, far);
                    }
                    assert_eq!((st.cfg.bar.rows(), st.cfg.bar.order.len()), (1, start.order.len()));
                }
                st.cfg.bar = start.clone();
            }
        }
    }
}
