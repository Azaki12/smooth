//! Where the islands go: side by side, the whole row in the middle of the screen.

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

/// By how much another place has to be nearer. On a full bar the end of one part is where the next begins, and a hand is never quite still.
const FIRM: f32 = 8.0;
/// Where an island belongs that is let go with its middle at `at`: in which part of the bar, and before whom. That is the place it
/// would have to go the least way to. `others` are the ones it leaves behind, in their order, and `now` is where it belongs so far.
pub fn settle<K: Copy + PartialEq>(others: &[(Item<K>, Stand)], who: Item<K>, now: (Stand, Option<K>), at: f32, room: Room) -> (Stand, Option<K>) {
    let far = |(stand, before): (Stand, Option<K>)| {
        let mut row = others.to_vec();
        let place = before.and_then(|b| row.iter().position(|o| o.0.kind == b)).unwrap_or(row.len());
        row.insert(place, (who, stand));
        spread(&row, room).iter().find(|p| p.kind == who.kind).map_or(f32::MAX, |p| (p.x + p.w / 2.0 - at).abs())
    };
    let ends = [Stand::Start, Stand::Middle, Stand::End].map(|s| (s, None));
    let best = others.iter().map(|o| (o.1, Some(o.0.kind))).chain(ends).min_by(|a, b| far(*a).total_cmp(&far(*b)));
    best.filter(|b| far(*b) < far(now) - FIRM).unwrap_or(now)
}

/// Which row of the bar somebody means. `deep` counts the rows from the edge of the screen on, `now` is the one it is in.
pub fn row_at(deep: f32, now: usize) -> usize {
    if (deep - now as f32).abs() < 0.62 {
        now
    } else {
        deep.round().max(0.0) as usize
    }
}
/// Over which others an island is held that is `w` wide and has its middle at `at`. `columns` are the places of the others, with the
/// middle and the width of each, and `own` is the one it shares so far. Into another one goes who is right over it. But then the whole
/// row moves up by what is missing in it, and that alone may not take it out again: only being held right over the middle of another does.
pub fn over(columns: &[(f32, f32)], own: Option<usize>, at: f32, w: f32, gap: f32) -> Option<usize> {
    let stays = |c: &(f32, f32)| (at - c.0).abs() < (c.1 + w + gap) / 2.0 + FIRM;
    let within = |part: f32| columns.iter().position(|c| (at - c.0).abs() < c.1 * part);
    match own.filter(|o| columns.get(*o).is_some_and(stays)) {
        Some(o) => within(0.25).or(Some(o)),
        None => within(0.5),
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
    fn an_island_goes_over_the_one_it_is_held_over() {
        // Three of 100, and one of 140 that is dragged.
        let columns = [(100.0, 100.0), (208.0, 100.0), (316.0, 100.0)];
        assert_eq!([60.0, 100.0, 154.0, 210.0, 400.0].map(|at| over(&columns, None, at, 140.0, 8.0)), [Some(0), Some(0), None, Some(1), None]);
        // It stays there when the row has closed up behind it, and leaves when it is dragged beside it.
        assert_eq!([180.0, 240.0, 90.0].map(|at| over(&columns, Some(0), at, 140.0, 8.0)), [Some(0), Some(1), Some(0)]);
        // Narrow ones stand close: the next may begin before it has left the first.
        assert_eq!([140.0, 150.0, 166.0].map(|at| over(&[(100.0, 60.0), (166.0, 52.0)], Some(0), at, 64.0, 8.0)), [Some(0), Some(0), Some(1)]);
        assert_eq!((over(&[], None, 5.0, 10.0, 8.0), over(&[], Some(3), 5.0, 10.0, 8.0)), (None, None));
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
        // Dragged past its neighbour it changes places with it, there too.
        let others = [items[0], items[2], items[3], items[4]];
        let at = |x| settle(&others, items[1].0, (Start, None), x, of(Share::Even, 8.0));
        assert_eq!([at(288.0), at(300.0)], [(Start, None); 2]);
        assert_eq!([at(20.0), at(620.0)], [(Start, Some('d')), (Middle, Some('a'))]);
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
    #[test]
    fn an_island_settles_where_it_is_let_go() {
        use Stand::*;
        let it = |k, w| Item { kind: k, w };
        let others = [(it('a', 100.0), Middle), (it('b', 100.0), Middle), (it('e', 50.0), End)];
        let at = |x| settle(&others, it('i', 60.0), (Middle, None), x, room(1000.0));
        assert_eq!([at(-20.0), at(38.0), at(190.0)], [(Start, None); 3]);
        assert_eq!(
            [at(300.0), at(440.0), at(450.0), at(549.0), at(555.0), at(700.0)],
            [(Middle, Some('a')), (Middle, Some('a')), (Middle, Some('b')), (Middle, Some('b')), (Middle, None), (Middle, None)]
        );
        assert_eq!([at(800.0), at(940.0), at(1000.0)], [(End, Some('e')), (End, None), (End, None)]);
        let alone = |x| settle::<char>(&[], it('i', 60.0), (Middle, None), x, room(1000.0));
        assert_eq!([alone(200.0).0, alone(500.0).0, alone(900.0).0], [Start, Middle, End]);
    }
    /// A wide one used to jump as soon as it was taken by its end, and a narrow one had to be pulled far over it.
    #[test]
    fn an_island_that_is_only_taken_stays_where_it_is() {
        use Stand::*;
        let it = |k, w| Item { kind: k, w };
        for length in [1100.0, 1400.0, 2000.0] {
            let all = [(it('s', 90.0), Start), (it('t', 300.0), Start), (it('p', 60.0), Middle), (it('a', 340.0), Middle), (it('m', 30.0), Middle), (it('e', 50.0), End), (it('f', 80.0), End)];
            let placed = spread(&all, room(length));
            for (n, (who, stand)) in all.iter().enumerate() {
                let mut others = all.to_vec();
                others.remove(n);
                let now = (*stand, all.get(n + 1).filter(|o| o.1 == *stand).map(|o| o.0.kind));
                let middle = placed[n].x + placed[n].w / 2.0;
                for off in [-14.0, 0.0, 14.0] {
                    assert_eq!(settle(&others, *who, now, middle + off, room(length)), now, "{} moved by {off} on {length}", who.kind);
                }
            }
        }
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
