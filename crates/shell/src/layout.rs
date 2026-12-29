//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::{bar, side};
use smooth_compose::painter::Shared;
use smooth_core::config::{Edge, Island, Stand};
use smooth_core::layout::{fit_apps, grow, spread, Item, Placed, Room};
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
/// The strip kept free for the bar.
pub fn strip(edge: Edge) -> f32 {
    thick(edge) + MARGIN * 2.0 - 4.0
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
    let mut items: Vec<_> = order.iter().map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { turned(bar::size(st, sh, *ctx, *i)).0 } }).collect();
    // Keep the user's position in the order even when all favourite apps are closed.
    items.retain(|i| i.kind != Island::Tray || i.w > 0.0);
    // The apps take what the others leave.
    let n = st.tasks_on(ctx.monitor).len();
    loop {
        let others: f32 = items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w + least).sum();
        let (one, left) = (10.0 + bar::SLOT, all - MARGIN * 2.0 - others);
        ctx.apps = fit_apps(n, bar::SLOT, one, left);
        if ctx.apps >= n.min(4) && left >= one {
            break;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the pill go first.
        let far = |i: &Item<Island>| order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid);
        let Some(out) = items.iter().filter(|i| !i.kind.fixed()).max_by_key(|i| far(i)).map(|i| i.kind) else { break };
        items.retain(|i| i.kind != out);
    }
    for i in items.iter_mut().filter(|i| i.kind == Island::Apps) {
        i.w = turned(bar::size(st, sh, *ctx, Island::Apps)).0;
    }
    let mut placed = spread(&items.iter().map(|i| (*i, st.cfg.bar.stand(i.kind))).collect::<Vec<_>>(), room);
    if let Some((i, s)) = grown {
        // A panel stays over its island, and one from the side opens away from the pill.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match (st.cfg.bar.stand(i), at.cmp(&mid)) {
            (Stand::Start, _) => 0.0,
            (Stand::End, _) | (_, Ordering::Less) => 1.0,
            (_, Ordering::Equal) => 0.5,
            (_, Ordering::Greater) => 0.0,
        };
        placed = grow(&placed, i, turned(s).0, hold, all, least, MARGIN);
    }
    let line = MARGIN + thick(edge) / 2.0;
    let place = |p: Placed<Island>| {
        let rest = if edge.upright() || p.kind == Island::Pill { thick(edge) } else { bar::H };
        let deep = match grown {
            Some((i, s)) if i == p.kind => turned(s).1,
            _ if p.kind == Island::Pill => turned(bar::size(st, sh, *ctx, p.kind)).1,
            _ => rest,
        };
        // Panels grow away from the edge.
        let near = line - rest / 2.0;
        let from = if edge.far() { wide - near - deep } else { near };
        (p.kind, if edge.upright() { rect(from, p.x, deep, p.w) } else { rect(p.x, from, p.w, deep) })
    };
    placed.into_iter().map(place).collect()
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
    let deep = if edge.upright() { thick(edge) } else { bar::pill_height(st) };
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
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let edge = st.cfg.bar.edge;
    let strip = strip(edge);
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
        true => (from.x, if from.y + s.1 > ctx.h - MARGIN { from.y - s.1 } else { from.y }),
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
    fn tray_only_takes_space_for_visible_pins() {
        let sh = shared();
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
        let sh = shared();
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
        let sh = shared();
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
        let sh = shared();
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
        let sh = shared();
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
        let sh = shared();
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
        let sh = shared();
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
        let sh = shared();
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
        let sh = shared();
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
}
