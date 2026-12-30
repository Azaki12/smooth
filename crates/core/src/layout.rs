//! Where the islands go: side by side, or where somebody has put them.

use crate::config::{Share, Stand};
use crate::{rect, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item<K> {
    pub kind: K,
    pub w: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed<K> {
    pub kind: K,
    pub x: f32,
    pub w: f32,
}

/// A row of islands, centred as a whole.
pub fn row<K: Copy>(items: &[Item<K>], width: f32, gap: f32) -> Vec<Placed<K>> {
    let total = items.iter().map(|i| i.w + gap).sum::<f32>() - gap;
    let mut x = ((width - total) / 2.0).round();
    let mut out = Vec::with_capacity(items.len());
    for i in items {
        out.push(Placed { kind: i.kind, x, w: i.w });
        x += i.w + gap;
    }
    out
}

/// How much room there is, and how it is shared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub length: f32,
    /// What is wanted between two of them. There is less when they need the room themselves.
    pub gap: f32,
    pub margin: f32,
    pub share: Share,
}
impl Room {
    /// On a full bar.
    const TIGHT: f32 = 8.0;
    pub fn least(&self) -> f32 {
        self.gap.min(Self::TIGHT)
    }
}

/// The same with some of them at the ends of the bar. Those in the middle stay in the middle as long as there is room, and step aside
/// for the others when there is not.
pub fn spread<K: Copy>(items: &[(Item<K>, Stand)], room: Room) -> Vec<Placed<K>> {
    let Room { length, margin, share, .. } = room;
    let all: f32 = items.iter().map(|i| i.0.w).sum();
    let fits = if items.len() > 1 { (length - 2.0 * margin - all) / (items.len() - 1) as f32 } else { 0.0 };
    if share == Share::Even && items.len() > 1 && fits >= room.least() {
        let mut x = margin;
        let row = [Stand::Start, Stand::Middle, Stand::End].into_iter().flat_map(|s| items.iter().filter(move |i| i.1 == s));
        return row
            .map(|(i, _)| {
                let p = Placed { kind: i.kind, x: x.round(), w: i.w };
                x += i.w + fits;
                p
            })
            .collect();
    }
    let gap = room.gap.min(fits.max(room.least()));
    let part = |s: Stand| items.iter().filter(|i| i.1 == s).map(|i| i.0).collect::<Vec<_>>();
    let wide = |v: &[Item<K>]| v.iter().map(|i| i.w + gap).sum::<f32>() - gap;
    let (start, middle, end) = (part(Stand::Start), part(Stand::Middle), part(Stand::End));
    let from = (length - margin - wide(&end)).floor();
    let mut x = match share {
        Share::Balanced => {
            let left = if start.is_empty() { 0.0 } else { margin + wide(&start) };
            let right = if end.is_empty() { length } else { from };
            ((left + right - wide(&middle)) / 2.0).round()
        }
        _ => ((length - wide(&middle)) / 2.0).round(),
    };
    if !end.is_empty() {
        x = x.min(from - gap - wide(&middle));
    }
    if !start.is_empty() {
        x = x.max(margin + wide(&start) + gap);
    }
    let mut out = Vec::with_capacity(items.len());
    for (part, mut x) in [(start, margin), (middle, x), (end, from)] {
        for i in part {
            out.push(Placed { kind: i.kind, x, w: i.w });
            x += i.w + gap;
        }
    }
    out
}

/// As close as this counts as right beside each other, or right at the end.
const TOUCH: f32 = 3.0;
/// How far apart they are where there is no room for more.
fn tight(all: f32, n: usize, room: Room) -> f32 {
    let fits = if n > 1 { (room.length - 2.0 * room.margin - all) / (n - 1) as f32 } else { room.gap };
    room.gap.min(fits.max(room.least()))
}
/// Those that stand beside each other, group by group, each where somebody has put it: 0 is the beginning of the bar, 1 the end, and 0.5
/// has the middle of the group in the middle. So a group stays on the bar however wide it gets. Groups that need the same room push each
/// other aside, both by as much, except from an end of the bar.
pub fn rest<K: Copy>(groups: &[(f32, Vec<Item<K>>)], room: Room) -> Vec<Placed<K>> {
    let groups: Vec<_> = groups.iter().filter(|g| !g.1.is_empty()).collect();
    let (n, all) = groups.iter().flat_map(|g| &g.1).fold((0, 0.0), |(n, all), i| (n + 1, all + i.w));
    let gap = tight(all, n, room);
    // Counted without those before it, nobody may be left of who comes earlier. Who would be shares a place with them.
    let mut pools: Vec<(f32, f32, usize)> = vec![];
    let mut before = 0.0;
    for (at, items) in &groups {
        let w = items.iter().map(|i| i.w + gap).sum::<f32>();
        let x = room.margin + at.clamp(0.0, 1.0) * (room.length - 2.0 * room.margin - w + gap).max(0.0) - before;
        let mut pool = (x, if *at <= 0.0 || *at >= 1.0 { 1e4 } else { 1.0 }, 1);
        while let Some(last) = pools.last().filter(|l| l.0 > pool.0).copied() {
            pool = ((last.0 * last.1 + pool.0 * pool.1) / (last.1 + pool.1), last.1 + pool.1, last.2 + pool.2);
            pools.pop();
        }
        pools.push(pool);
        before += w;
    }
    let last = (room.length - room.margin - before + gap).max(room.margin);
    let mut out = Vec::with_capacity(n);
    let mut before = 0.0;
    for ((_, items), x) in groups.iter().zip(pools.iter().flat_map(|p| std::iter::repeat_n(p.0, p.2))) {
        for i in items {
            out.push(Placed { kind: i.kind, x: (x.clamp(room.margin, last) + before).round(), w: i.w });
            before += i.w + gap;
        }
    }
    out
}
/// The row as it is now, on a bar somebody has arranged: `slots` is where they put everything and how long it was then, `items` is who is there
/// and how long they are, in the same order. Who has another length by now keeps the side on which it touches somebody, and only those in its
/// way step aside, away from the middle of the bar. Who has no slot stands behind the one before it.
pub fn hold<K: Copy + PartialEq>(slots: &[Placed<K>], items: &[Item<K>], room: Room) -> Vec<Placed<K>> {
    let (from, to) = (room.margin, room.length - room.margin);
    let then = tight(slots.iter().map(|p| p.w).sum(), slots.len(), room) + TOUCH;
    let gap = tight(items.iter().map(|i| i.w).sum(), items.len(), room);
    let side = |n: usize| {
        let s = slots[n];
        let before = n > 0 && s.x - slots[n - 1].x - slots[n - 1].w <= then;
        let behind = slots.get(n + 1).is_some_and(|b| b.x - s.x - s.w <= then);
        match (s.x - from <= TOUCH, to - s.x - s.w <= TOUCH, before, behind) {
            (true, false, ..) | (false, false, true, false) => 0.0,
            (false, true, ..) | (false, false, false, true) => 1.0,
            _ => 0.5,
        }
    };
    let slot = |k: K| slots.iter().position(|s| s.kind == k);
    let mut row: Vec<Placed<K>> = Vec::with_capacity(items.len());
    for (n, i) in items.iter().enumerate() {
        let x = match (slot(i.kind), row.last(), items.get(n + 1).and_then(|b| slot(b.kind))) {
            (Some(s), ..) => (slots[s].x + (slots[s].w - i.w) * side(s)).round(),
            (None, Some(p), _) => p.x + p.w + gap,
            (None, None, Some(b)) => slots[b].x - gap - i.w,
            (None, None, None) => from,
        };
        row.push(Placed { kind: i.kind, x, w: i.w });
    }
    let off = |p: &Placed<K>| (p.x + p.w / 2.0 - room.length / 2.0).abs();
    let Some(still) = (0..row.len()).filter(|n| slot(row[*n].kind).is_some()).min_by(|a, b| off(&row[*a]).total_cmp(&off(&row[*b]))) else { return row };
    let at = row[still];
    forward(&mut row[still + 1..], at.x + at.w + gap, gap);
    backward(&mut row[..still], at.x - gap, gap);
    forward(&mut row, from, gap);
    backward(&mut row, to, gap);
    row
}
/// Nobody on anybody else, and all of them on the bar.
pub fn apart<K>(mut row: Vec<Placed<K>>, room: Room) -> Vec<Placed<K>> {
    let gap = tight(row.iter().map(|p| p.w).sum(), row.len(), room);
    forward(&mut row, room.margin, gap);
    backward(&mut row, room.length - room.margin, gap);
    row
}
fn forward<K>(row: &mut [Placed<K>], mut from: f32, gap: f32) {
    for p in row {
        p.x = p.x.max(from);
        from = p.x + p.w + gap;
    }
}
fn backward<K>(row: &mut [Placed<K>], mut to: f32, gap: f32) {
    for p in row.iter_mut().rev() {
        p.x = p.x.min(to - p.w);
        to = p.x - gap;
    }
}
/// By how much two islands have to be over each other for the one to stand on the other.
const FOOT: f32 = 4.0;
/// Whether something from `x` on that is `w` long stands on somebody in the row below it.
pub fn stands<K>(row: &[Placed<K>], x: f32, w: f32) -> bool {
    row.iter().any(|p| (p.x + p.w).min(x + w) - p.x.max(x) > FOOT)
}
/// Whether one more that is `w` long goes into a row.
pub fn fits<K>(row: &[Placed<K>], w: f32, room: Room) -> bool {
    row.iter().map(|p| p.w + room.least()).sum::<f32>() + w <= room.length - 2.0 * room.margin
}
/// `who` goes into a row where it is.
pub fn put_in<K: Copy>(row: &mut Vec<Placed<K>>, who: Placed<K>, room: Room) {
    let n = row.iter().filter(|p| p.x + p.w / 2.0 < who.x + who.w / 2.0).count();
    *row = put(row, n, who, room);
}
/// Who stands on nobody comes down until it does, or is in the row at the edge of the screen. The rows are counted from there.
pub fn fall<K: Copy>(rows: &mut Vec<Vec<Placed<K>>>, room: Room) {
    for n in 1..rows.len() {
        for p in std::mem::take(&mut rows[n]) {
            let mut to = n;
            while to > 0 && !stands(&rows[to - 1], p.x, p.w) && fits(&rows[to - 1], p.w, room) {
                to -= 1;
            }
            put_in(&mut rows[to], p, room);
        }
    }
    while rows.last().is_some_and(|r| r.is_empty()) {
        rows.pop();
    }
}
/// `who` goes to its place among `others`, behind the first `n` of them. Those move only as far as they have to, and it gives way itself only where the bar ends.
pub fn put<K: Copy>(others: &[Placed<K>], n: usize, who: Placed<K>, room: Room) -> Vec<Placed<K>> {
    let mut row = others.to_vec();
    row.insert(n, who);
    let gap = tight(row.iter().map(|p| p.w).sum(), row.len(), room);
    forward(&mut row[n + 1..], who.x + who.w + gap, gap);
    backward(&mut row[..n], who.x - gap, gap);
    forward(&mut row, room.margin, gap);
    backward(&mut row, room.length - room.margin, gap);
    row
}
/// The same row in groups, as `rest` wants it: where each one begins a group, and `None` for who stands right behind the one before.
pub fn groups<K: Copy>(row: &[Placed<K>], room: Room) -> Vec<(K, Option<f32>)> {
    let gap = tight(row.iter().map(|p| p.w).sum(), row.len(), room);
    let begins = |i: usize| i == 0 || row[i].x - row[i - 1].x - row[i - 1].w > gap + TOUCH;
    let place = |i: usize| {
        let end = (i + 1..row.len()).find(|k| begins(*k)).unwrap_or(row.len()) - 1;
        let (from, left) = (row[i].x - room.margin, room.length - room.margin - row[end].x - row[end].w);
        match (from <= TOUCH, left <= TOUCH) {
            (true, false) => 0.0,
            (false, true) => 1.0,
            (true, true) => 0.5,
            _ => (from / (from + left) * 1e5).round() / 1e5,
        }
    };
    row.iter().enumerate().map(|(i, p)| (p.kind, begins(i).then(|| place(i)))).collect()
}

/// Which row of the bar somebody means. `deep` counts the rows from the edge of the screen on, `now` is the one it is in.
pub fn row_at(deep: f32, now: usize) -> usize {
    if (deep - now as f32).abs() < 0.62 {
        now
    } else {
        deep.round().max(0.0) as usize
    }
}
/// One island of a row takes a different width and the others make room for it. `hold` says which
/// point of it stays where it was: 0 is the left edge, 1 the right one. Who no longer fits is left out.
pub fn grow<K: Copy + PartialEq>(row: &[Placed<K>], who: K, w: f32, hold: f32, width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let Some(at) = row.iter().position(|p| p.kind == who) else { return row.to_vec() };
    let (old, last) = (row[at], (width - margin - w).max(margin));
    let new = Placed { x: (old.x + (old.w - w) * hold).round().clamp(margin, last), w, ..old };
    let mut out = vec![new];
    // Who stood apart moves only when it has to.
    let apart = |i: usize| row[i + 1].x - row[i].x - row[i].w - gap > 0.5;
    let mut x = new.x;
    for (i, p) in row[..at].iter().enumerate().rev() {
        x -= gap + p.w;
        if apart(i) {
            x = x.min(p.x);
        }
        if x < margin {
            break;
        }
        out.insert(0, Placed { x, ..*p });
    }
    let mut x = new.x + new.w + gap;
    for (i, p) in row.iter().enumerate().skip(at + 1) {
        if apart(i - 1) {
            x = x.max(p.x);
        }
        if x + p.w > width - margin {
            break;
        }
        out.push(Placed { x, ..*p });
        x += p.w + gap;
    }
    out
}

/// How many apps fit. With overflow one slot goes to the "more" button.
pub fn fit_apps(count: usize, slot: f32, pad: f32, room: f32) -> usize {
    let slots = ((room - pad) / slot).floor().max(1.0) as usize;
    if count <= slots {
        count
    } else {
        slots.saturating_sub(1)
    }
}

/// Where a dragged thing belongs, given the centres of all things in order (its own included).
/// A neighbour gives way only once the pointer passes its centre.
pub fn drop_index(centres: &[f32], from: usize, x: f32) -> usize {
    let mut i = from;
    while i + 1 < centres.len() && x > centres[i + 1] {
        i += 1;
    }
    while i > 0 && x < centres[i - 1] {
        i -= 1;
    }
    i
}

/// What the pointer means with something it carries along a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// To put it here.
    Place(usize),
    /// Into this one, to share its place.
    Onto(usize),
}
/// `centres` are those of the row in order, `own` the one that is carried if it stands there already. Closer to another one than
/// `near`, it is meant to go into that; with 0 it only ever moves past.
pub fn aim(centres: &[f32], own: Option<usize>, at: f32, near: f32) -> Aim {
    let others = || centres.iter().enumerate().filter(|c| Some(c.0) != own);
    match others().find(|c| (c.1 - at).abs() < near) {
        Some((i, _)) => Aim::Onto(i),
        None => Aim::Place(others().filter(|c| *c.1 < at).count()),
    }
}

/// The one of `centres` that a point is closest to.
pub fn nearest(centres: &[(f32, f32)], at: (f32, f32)) -> Option<usize> {
    let far = |c: &(f32, f32)| (c.0 - at.0).hypot(c.1 - at.1);
    (0..centres.len()).min_by(|a, b| far(&centres[*a]).total_cmp(&far(&centres[*b])))
}

pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from != to && from < v.len() && to < v.len() {
        let x = v.remove(from);
        v.insert(to, x);
    }
}

/// Where a window of that size goes when it is dropped at a point: around it, but never over the
/// edges of `work`, and no larger than that.
pub fn land(size: (f32, f32), at: (f32, f32), work: Rect) -> Rect {
    let (w, h) = (size.0.min(work.w), size.1.min(work.h));
    let within = |v: f32, a: f32, b: f32| v.clamp(a, b.max(a)).round();
    rect(within(at.0 - w / 2.0, work.x, work.right() - w), within(at.1 - h / 2.0, work.y, work.bottom() - h), w, h)
}

/// Tight bounding box `(x, y, w, h)` covering `boxes`, clamped to `0..w` and `0..h`.
/// Empty input yields `(0, 0, 1, 1)` so an input window stays tiny and never spans the screen.
pub fn input_bounds(boxes: &[(i32, i32, i32, i32, i32)], w: i32, h: i32) -> (i32, i32, i32, i32) {
    let (mw, mh) = (w.max(0), h.max(0));
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &(l, t, r, b, _) in boxes {
        let (l, t, r, b) = (l.clamp(0, mw), t.clamp(0, mh), r.clamp(0, mw), b.clamp(0, mh));
        if r > l && b > t {
            min_x = min_x.min(l);
            min_y = min_y.min(t);
            max_x = max_x.max(r);
            max_y = max_y.max(b);
        }
    }
    if min_x < max_x && min_y < max_y {
        (min_x, min_y, max_x - min_x, max_y - min_y)
    } else {
        (0, 0, 1, 1)
    }
}

/// Where something that was at `place` goes, so that all of it is on one of these `screens` (`x, y, w, h`): the one that has most of
/// it, or the nearest. Screens come and go while nobody is looking.
pub fn reachable(place: (i32, i32), size: (i32, i32), screens: &[(i32, i32, i32, i32)]) -> (i32, i32) {
    let on = |s: &(i32, i32, i32, i32)| {
        let w = (place.0 + size.0).min(s.0 + s.2) - place.0.max(s.0);
        let h = (place.1 + size.1).min(s.1 + s.3) - place.1.max(s.1);
        w.max(0) as i64 * h.max(0) as i64
    };
    let into = |s: &(i32, i32, i32, i32)| (place.0.min(s.0 + s.2 - size.0).max(s.0), place.1.min(s.1 + s.3 - size.1).max(s.1));
    let far = |s: &(i32, i32, i32, i32)| {
        let (x, y) = into(s);
        (x - place.0) as i64 * (x - place.0) as i64 + (y - place.1) as i64 * (y - place.1) as i64
    };
    screens.iter().max_by_key(|s| (on(s), -far(s))).map_or(place, into)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_stands_on_nobody_comes_down() {
        let room = Room { length: 1000.0, gap: 8.0, margin: 8.0, share: Share::Free };
        let p = |kind: char, x: f32, w: f32| Placed { kind, x, w };
        // b stands on a, c and e in the open, d on c.
        let mut rows = vec![vec![p('a', 100.0, 200.0)], vec![p('b', 250.0, 100.0), p('c', 500.0, 80.0)], vec![p('d', 520.0, 50.0)], vec![p('e', 800.0, 50.0)]];
        fall(&mut rows, room);
        assert_eq!(rows, [vec![p('a', 100.0, 200.0), p('c', 500.0, 80.0), p('e', 800.0, 50.0)], vec![p('b', 250.0, 100.0), p('d', 520.0, 50.0)]]);
        // Where there is no room below, it stays.
        let mut rows = vec![vec![p('a', 8.0, 900.0)], vec![p('b', 920.0, 72.0), p('c', 100.0, 50.0)]];
        fall(&mut rows, room);
        assert_eq!((rows[0].len(), rows[1].len()), (2, 1));
        let mut rows = vec![vec![p('a', 8.0, 900.0)], vec![p('b', 850.0, 142.0)]];
        assert!(stands(&rows[0], 850.0, 142.0) && !stands(&rows[0], 906.0, 80.0) && !fits(&rows[0], 80.0, room));
        rows[1][0] = p('b', 906.0, 80.0);
        fall(&mut rows, room);
        assert_eq!(rows[1].len(), 1);
        assert_eq!([(0.4, 0), (0.6, 0), (0.7, 0), (0.45, 1), (0.3, 1), (-3.0, 0), (2.2, 0)].map(|(d, now)| row_at(d, now)), [0, 0, 1, 1, 0, 0, 2]);
    }
    #[test]
    fn carried_over_a_row_it_goes_between_or_into_the_others() {
        let row = [21.0, 63.0, 105.0, 147.0];
        let from = |own, at| aim(&row, Some(own), at, 13.0);
        assert_eq!([from(1, 63.0), from(1, 88.0), from(1, 38.0)], [Aim::Place(1); 3], "it stays where it is until it reaches another one");
        assert_eq!([from(1, 95.0), from(1, 116.0), from(1, 10.0)], [Aim::Onto(2), Aim::Onto(2), Aim::Onto(0)]);
        assert_eq!([from(1, 119.0), from(1, 5.0), from(1, 900.0)], [Aim::Place(2), Aim::Place(0), Aim::Place(3)]);
        assert_eq!([aim(&row, None, 84.0, 13.0), aim(&row, None, 60.0, 13.0), aim(&row, None, 900.0, 13.0)], [Aim::Place(2), Aim::Onto(1), Aim::Place(4)]);
        assert_eq!([aim(&row, Some(1), 104.0, 0.0), aim(&row, Some(1), 106.0, 0.0), aim(&[], None, 5.0, 13.0)], [Aim::Place(1), Aim::Place(2), Aim::Place(0)]);
    }
    #[test]
    fn what_floats_can_always_be_reached() {
        let one = [(0, 0, 1920, 1040)];
        let two = [(0, 0, 1920, 1040), (1920, -200, 1280, 984)];
        let size = (344, 420);
        assert_eq!(reachable((100, 200), size, &one), (100, 200), "it stays where it is");
        assert_eq!(reachable((2500, 100), size, &two), (2500, 100));
        // That screen has been unplugged.
        assert_eq!(reachable((2500, 100), size, &one), (1576, 100));
        assert_eq!(reachable((-900, -900), size, &two), (0, 0));
        // Half outside, and mostly on the other screen.
        assert_eq!(reachable((1800, 300), size, &two), (1920, 300));
        assert_eq!(reachable((-200, 900), size, &one), (0, 620));
        // Larger than the screen: at least its beginning can be seen.
        assert_eq!(reachable((50, 50), (3000, 2000), &one), (0, 0));
        assert_eq!(reachable((7, 8), size, &[]), (7, 8));
    }
    #[test]
    fn a_dropped_window_stays_on_its_screen() {
        let work = rect(-1920.0, 360.0, 1920.0, 1040.0);
        assert_eq!(land((800.0, 600.0), (-960.0, 880.0), work), rect(-1360.0, 580.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1919.0, 361.0), work), rect(-1920.0, 360.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1.0, 1399.0), work), rect(-800.0, 800.0, 800.0, 600.0));
        assert_eq!(land((2560.0, 1400.0), (-5.0, 900.0), work), work);
    }
    fn it(k: char, w: f32) -> Item<char> {
        Item { kind: k, w }
    }
    fn room(length: f32) -> Room {
        Room { length, gap: 8.0, margin: 8.0, share: Share::Middle }
    }
    #[test]
    fn the_room_can_be_shared_evenly() {
        use Stand::*;
        let items = [(it('d', 100.0), Start), (it('m', 120.0), Start), (it('p', 200.0), Middle), (it('a', 300.0), Middle), (it('s', 180.0), End)];
        let gaps = |r: Room| spread(&items, r).windows(2).map(|w| (w[1].x - w[0].x - w[0].w).round() as i32).collect::<Vec<_>>();
        let of = |share, gap| Room { share, gap, ..room(1396.0) };
        assert_eq!(gaps(of(Share::Even, 8.0)), [120; 4]);
        assert_eq!(gaps(of(Share::Balanced, 20.0)), [20, 220, 20, 220]);
        assert_eq!(gaps(of(Share::Middle, 20.0)), [20, 190, 20, 250]);
        // Whatever is wanted, on a full bar they only just keep apart, and nobody leaves the screen.
        for share in [Share::Even, Share::Balanced, Share::Middle] {
            let r = Room { share, gap: 40.0, ..room(956.0) };
            assert_eq!(gaps(r), [10; 4], "{share:?}");
            let p = spread(&items, r);
            assert_eq!((p[0].x, p[4].x + p[4].w), (8.0, 948.0), "{share:?}");
        }
        assert_eq!(spread(&items[2..3], of(Share::Even, 8.0))[0].x, 598.0, "one alone stands in the middle");
    }
    fn even(p: &[Placed<char>]) -> bool {
        p.windows(2).all(|w| (w[1].x - w[0].x - w[0].w - 8.0).abs() < 1e-3)
    }
    #[test]
    fn the_row_is_centred_whatever_is_in_it() {
        for items in [vec![it('p', 230.0)], vec![it('s', 232.0), it('p', 230.0), it('a', 346.0), it('i', 96.0)], vec![it('p', 200.0), it('a', 300.0)]] {
            let p = row(&items, 1920.0, 8.0);
            let last = p.last().unwrap();
            assert!(even(&p) && p.len() == items.len(), "{p:?}");
            assert!((p[0].x - (1920.0 - last.x - last.w)).abs() <= 1.0, "{p:?}");
        }
    }
    #[test]
    fn neighbours_step_back_from_the_one_that_grows() {
        let r = row(&[it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1200.0, 8.0);
        let p = grow(&r, 'p', 400.0, 0.5, 1200.0, 8.0, 8.0);
        assert!(even(&p) && p.len() == 3);
        assert_eq!(p[1].x + 200.0, r[1].x + 100.0, "it stays over the same place");
        // The one at the end grows outwards and nobody has to move.
        let p = grow(&r, 's', 300.0, 1.0, 1200.0, 8.0, 8.0);
        assert_eq!((p[0].x + p[0].w, p[1], p[2]), (r[0].x + r[0].w, r[1], r[2]));
    }
    #[test]
    fn what_grows_stays_on_the_screen() {
        let r = row(&[it('w', 100.0), it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1000.0, 8.0);
        let p = grow(&r, 's', 400.0, 1.0, 1000.0, 8.0, 8.0);
        assert_eq!(p[0], Placed { kind: 's', x: 8.0, w: 400.0 });
        assert!(even(&p) && p.last().unwrap().x + p.last().unwrap().w <= 992.0);
        assert_eq!(p.iter().map(|p| p.kind).collect::<String>(), "spa", "the outermost gives way");
    }
    #[test]
    fn some_stand_at_the_ends() {
        use Stand::*;
        let xs = |v: &[Placed<char>]| v.iter().map(|p| (p.kind, p.x)).collect::<Vec<_>>();
        let items = |mid: f32| vec![(it('p', mid), Middle), (it('a', 100.0), End), (it('s', 200.0), Start), (it('b', 50.0), End)];
        assert_eq!(xs(&spread(&items(200.0), room(1000.0))), [('s', 8.0), ('p', 400.0), ('a', 834.0), ('b', 942.0)]);
        // The middle gives way before anything lies on top of each other.
        assert_eq!(spread(&items(602.0), room(1000.0))[1].x, 216.0);
        let wide = spread(&[(it('p', 700.0), Middle), (it('a', 200.0), End)], room(1000.0));
        assert_eq!(xs(&wide), [('p', 84.0), ('a', 792.0)]);
        let all = [it('p', 200.0), it('a', 300.0)];
        assert_eq!(spread(&all.map(|i| (i, Middle)), room(1000.0)), row(&all, 1000.0, 8.0));
        // What grows in the middle does not pull the ends along.
        let r = spread(&items(200.0), room(1000.0));
        assert_eq!(xs(&grow(&r, 'p', 300.0, 0.5, 1000.0, 8.0, 8.0)), [('s', 8.0), ('p', 350.0), ('a', 834.0), ('b', 942.0)]);
        assert_eq!(xs(&grow(&r, 'p', 700.0, 0.5, 1000.0, 8.0, 8.0)), [('p', 150.0), ('a', 858.0)]);
    }
    fn xs(v: &[Placed<char>]) -> Vec<(char, f32)> {
        v.iter().map(|p| (p.kind, p.x)).collect()
    }
    #[test]
    fn everything_stays_where_it_was_put() {
        let r = room(1000.0);
        let row = |w: f32| vec![(0.0, vec![it('s', 100.0)]), (0.25, vec![it('m', w)]), (0.5, vec![it('p', 200.0), it('a', 100.0)]), (1.0, vec![it('e', 50.0)])];
        assert_eq!(xs(&rest(&row(80.0), r)), [('s', 8.0), ('m', 234.0), ('p', 346.0), ('a', 554.0), ('e', 942.0)]);
        // And comes back there when who has pushed it away is narrow again. From the end nobody is pushed.
        let wide = rest(&row(360.0), r);
        assert!(wide.windows(2).all(|w| w[1].x - w[0].x - w[0].w >= 8.0) && wide[2].x > 346.0, "{wide:?}");
        assert_eq!((wide[0].x, wide[4].x), (8.0, 942.0));
        let full = rest(&row(500.0), r);
        assert!((full[4].x + full[4].w) <= 992.0 && full[0].x >= 8.0 && full.windows(2).all(|w| w[1].x - w[0].x - w[0].w >= 8.0), "{full:?}");
        assert!(rest::<char>(&[], r).is_empty() && rest::<char>(&[(0.5, vec![])], r).is_empty());
        // On a wider screen the ends stay the ends.
        let on = rest(&row(80.0), room(2000.0));
        assert_eq!((on[0].x, on[2].x + 154.0, on[4].x), (8.0, 1000.0, 1942.0));
    }
    #[test]
    fn who_is_put_somewhere_is_there() {
        let r = room(1000.0);
        let others = [('s', 8.0, 100.0), ('p', 400.0, 200.0), ('a', 608.0, 100.0)].map(|(kind, x, w)| Placed { kind, x, w });
        let at = |n, x| put(&others, n, Placed { kind: 'i', x, w: 60.0 }, r);
        // In the open: nobody moves, and it is not pulled to anybody.
        for x in [130.0, 200.0, 301.0, 331.0] {
            assert_eq!(xs(&at(1, x)), [('s', 8.0), ('i', x), ('p', 400.0), ('a', 608.0)]);
        }
        assert_eq!(xs(&at(3, 800.0)), [('s', 8.0), ('p', 400.0), ('a', 608.0), ('i', 800.0)]);
        // Half over somebody: that one makes room, and who stands behind it as well.
        assert_eq!(xs(&at(1, 360.0)), [('s', 8.0), ('i', 360.0), ('p', 428.0), ('a', 636.0)]);
        assert_eq!(xs(&at(2, 590.0)), [('s', 8.0), ('p', 382.0), ('i', 590.0), ('a', 658.0)]);
        // Never off the bar, and never on top of each other.
        assert_eq!(xs(&at(0, -50.0)), [('i', 8.0), ('s', 76.0), ('p', 400.0), ('a', 608.0)]);
        assert_eq!(xs(&at(3, 990.0)).last(), Some(&('i', 932.0)));
        // Whatever comes of it is the same when it is laid out again.
        for (n, x) in [(1, 130.0), (1, 331.0), (1, 360.0), (2, 590.0), (0, -50.0), (3, 990.0), (3, 720.0)] {
            let row = at(n, x);
            let mut all: Vec<(f32, Vec<Item<char>>)> = vec![];
            for (p, (_, begins)) in row.iter().zip(groups(&row, r)) {
                match begins {
                    Some(f) => all.push((f, vec![it(p.kind, p.w)])),
                    None => all.last_mut().unwrap().1.push(it(p.kind, p.w)),
                }
            }
            for (a, b) in row.iter().zip(rest(&all, r)) {
                assert!((a.x - b.x).abs() <= TOUCH && a.kind == b.kind, "{n} {x}: {row:?} {all:?}");
            }
        }
    }
    #[test]
    fn who_changes_its_length_moves_only_those_in_its_way() {
        let r = room(1000.0);
        let g = r.gap;
        // Two on the left that touch, the pill in the middle with the apps behind it, and one in the corner.
        let slots = [('s', 8.0, 100.0), ('m', 108.0 + g, 50.0), ('p', 400.0, 200.0), ('a', 600.0 + g, 100.0), ('d', 900.0, 92.0)].map(|(kind, x, w)| Placed { kind, x, w });
        let with = |k: char, w: f32| hold(&slots, &slots.map(|s| Item { kind: s.kind, w: if s.kind == k { w } else { s.w } }), r);
        let at = |row: &[Placed<char>]| row.iter().map(|p| p.x).collect::<Vec<_>>();
        let was = at(&slots);
        assert_eq!(at(&with('a', 100.0)), was);
        // Fewer apps, or more as long as there is room: nobody moves, nor do the apps leave the pill.
        assert_eq!((at(&with('a', 40.0)), at(&with('a', 200.0))), (was.clone(), was.clone()));
        // No more room: the one behind them is in the corner, so they go the other way.
        let row = with('a', 330.0);
        assert_eq!((row[4].x, row[3].x), (900.0, 900.0 - g - 330.0));
        assert_eq!((row[0].x, row[1].x), (was[0], was[1]));
        // In a corner and in the middle.
        assert_eq!(with('d', 60.0)[4].x, 932.0);
        let row = with('s', 130.0);
        assert_eq!((row[0].x, row[1].x, row[2].x), (8.0, 138.0 + g, 400.0));
        // Somebody new stands behind the one before, and whoever has gone leaves a gap.
        let all: Vec<_> = slots.iter().map(|s| it(s.kind, s.w)).collect();
        let row = hold(&slots, &[all[0], all[1], it('n', 30.0), all[2], all[4]], r);
        assert_eq!(xs(&row), [('s', 8.0), ('m', was[1]), ('n', was[1] + 50.0 + g), ('p', 400.0), ('d', 900.0)]);
    }
    #[test]
    fn overflow_keeps_room_for_more() {
        assert_eq!(fit_apps(5, 40.0, 10.0, 210.0), 5);
        assert_eq!(fit_apps(6, 40.0, 10.0, 210.0), 4);
        assert_eq!(fit_apps(3, 40.0, 10.0, 0.0), 0);
    }
    #[test]
    fn neighbours_wait_for_the_pointer() {
        let c = [20.0, 60.0, 100.0, 140.0];
        assert_eq!(drop_index(&c, 1, 95.0), 1);
        assert_eq!(drop_index(&c, 1, 101.0), 2);
        assert_eq!(drop_index(&c, 1, 500.0), 3);
        assert_eq!(drop_index(&c, 3, 19.0), 0);
        let c = [(0.0, 0.0), (80.0, 0.0), (0.0, 90.0)];
        assert_eq!((nearest(&c, (50.0, 10.0)), nearest(&c, (90.0, 40.0)), nearest(&[], (0.0, 0.0))), (Some(1), Some(1), None));
        let mut v = vec![1, 2, 3, 4];
        move_item(&mut v, 0, 2);
        assert_eq!(v, [2, 3, 1, 4]);
    }
    #[test]
    fn input_bounds_tightly_wraps_active_regions() {
        assert_eq!(input_bounds(&[], 1920, 1080), (0, 0, 1, 1));
        assert_eq!(input_bounds(&[(500, 500, 500, 520, 0), (-50, -50, -10, -10, 0)], 1920, 1080), (0, 0, 1, 1));
        let bar_and_panel = [(400, 1020, 1520, 1080, 20), (760, 420, 1160, 1020, 24)];
        let b = input_bounds(&bar_and_panel, 1920, 1080);
        assert_eq!(b, (400, 420, 1120, 660));
        assert!(b.2 < 1920 && b.3 < 1080);
        assert_eq!(input_bounds(&[(-40, 1030, 2000, 1120, 18)], 1920, 1080), (0, 1030, 1920, 50));
    }
}
