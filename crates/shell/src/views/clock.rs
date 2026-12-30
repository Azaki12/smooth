//! The floating clock: the time, and the date if that is wanted, in whatever looks the user has chosen for it.
use crate::render;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::{Painter, Shared, TextStyle};
use smooth_compose::Align;
use smooth_core::cities::City;
use smooth_core::color::{rgb, Color};
use smooth_core::config::{Ahead, Clock, Corners, Day, Face, Floating, Ground, Weight};
use smooth_core::date::{minutes, Date};
use smooth_core::i18n::{backwards, long_date, plural, tr, weekday_short};
use smooth_core::{rect, Rect};

/// Of the size it comes with.
const TIME: f32 = 46.0;
const DATE: f32 = 15.0;
const DIAL: f32 = 168.0;
/// Each of the lines below, and what is written there.
const LINE: f32 = 22.0;
const SMALL: f32 = 13.5;
/// Before and after noon, next to the time.
const NOON: f32 = 0.42;

/// How large it is now, which is not written down while it is being pulled.
pub fn zoom(st: &State) -> f32 {
    st.desk.size.unwrap_or(st.cfg.clock.size)
}
fn own(name: &str, st: &State) -> Option<Color> {
    if name == "accent" {
        Some(st.pal.accent)
    } else {
        Color::parse(name)
    }
}
/// What the glass is coloured with, if it has a colour of its own.
fn back(st: &State) -> Option<Color> {
    let c = &st.cfg.clock;
    // One can still tell which one it is.
    let tint = if c.ground == Ground::Solid { 1.0 } else { st.cfg.look.tint.max(0.82) };
    own(&c.back, st).filter(|_| c.ground != Ground::Off).map(|b| b.alpha(tint))
}
/// What it is written in.
fn ink(st: &State) -> Color {
    own(&st.cfg.clock.color, st).unwrap_or_else(|| fits(st))
}
/// What can be read there.
pub fn fits(st: &State) -> Color {
    let c = &st.cfg.clock;
    match own(&c.back, st) {
        // Nobody knows what is behind it, but it has a shadow then.
        _ if c.ground == Ground::Off => Color::WHITE,
        Some(b) if b.contrast(rgb(0x101014)) > b.contrast(Color::WHITE) => rgb(0x101014),
        Some(_) => Color::WHITE,
        None => st.pal.text,
    }
}
/// The colour of the glass, roughly.
pub fn fits_behind(st: &State) -> Color {
    st.pal.solid
}
fn weight(c: &Floating) -> u16 {
    match c.weight {
        Weight::Thin => 300,
        Weight::Normal => 500,
        Weight::Bold => 700,
    }
}
/// The time, and what is written smaller behind it.
fn time(st: &State) -> (String, &'static str) {
    let c = &st.cfg.clock;
    let h24 = match c.hours {
        Clock::Auto => st.h24(),
        Clock::H24 => true,
        Clock::H12 => false,
    };
    let m = minutes(st.now);
    let mut t = st.clock_as(m, h24);
    let mut noon = "";
    if !h24 {
        noon = if t.ends_with("AM") { "AM" } else { "PM" };
        t.truncate(t.len() - 3);
    }
    if c.seconds {
        t += &format!(":{:02}", st.now.rem_euclid(60));
    }
    (t, noon)
}
fn date(st: &State) -> String {
    let d = st.today();
    match st.cfg.clock.day {
        Day::Off => String::new(),
        Day::Short => format!("{} {}", weekday_short(d.weekday()), d.d),
        Day::Long => smooth_core::i18n::capital(&long_date(d)),
    }
}
/// The time in other cities, and the days that are still to come.
fn lines(st: &State) -> Vec<(String, String)> {
    let c = &st.cfg.clock;
    let h24 = match c.hours {
        Clock::Auto => st.h24(),
        Clock::H24 => true,
        Clock::H12 => false,
    };
    use smooth_platform::util;
    let utc = util::now() + st.now - util::local_now();
    let away = |z: &str| util::in_zone(utc, z);
    let city = |x: &City| {
        let there = away(&x.zone)?;
        let d = Date::of(there);
        let t = st.clock_as(minutes(there), h24);
        Some((x.name.clone(), if d == st.today() { t } else { format!("{} {t}", weekday_short(d.weekday())) }))
    };
    let day = |x: &Ahead| {
        let n = x.on.days() - st.today().days();
        (n >= 0).then(|| (x.name.clone(), if n == 0 { tr("Today").into() } else { plural(n as u64, "day", "days") }))
    };
    c.cities.iter().filter_map(city).chain(c.days.iter().filter_map(day)).collect()
}
/// How wide and how tall all of them are.
fn below(st: &State, sh: &Shared, k: f32) -> (f32, f32) {
    let all = lines(st);
    if all.is_empty() {
        return (0.0, 0.0);
    }
    sh.in_family(&st.cfg.clock.font, || {
        let one = |(a, b): &(String, String)| sh.measure(a, SMALL * k, 400, None).0.min(190.0 * k) + sh.measure(&widest_of(b), SMALL * k, 600, None).0;
        (all.iter().map(one).fold(0.0, f32::max).ceil() + 22.0 * k, all.len() as f32 * LINE * k + 7.0 * k)
    })
}
/// The widest figure instead of each, so that nothing moves from one minute to the next.
fn widest_of(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect()
}
/// The room the figures of a time need, whatever time it is. Nothing around it moves then as the time goes on.
fn widest(sh: &Shared, t: &str, size: f32, weight: u16) -> f32 {
    let hours = t.find(':').unwrap_or(2);
    ('0'..='9')
        .map(|d| {
            let same: String = "0".repeat(2usize.saturating_sub(hours)).chars().chain(t.chars()).map(|c| if c.is_ascii_digit() { d } else { c }).collect();
            sh.measure(&same, size, weight, None).0
        })
        .fold(0.0, f32::max)
        .ceil()
}
/// The parts of a face with figures: how wide the time is, how wide what follows it, how tall it is, and the same of the date.
struct Parts {
    time: f32,
    noon: f32,
    tall: f32,
    date: (f32, f32),
}
fn parts(st: &State, sh: &Shared, k: f32) -> Parts {
    let c = &st.cfg.clock;
    sh.in_family(&c.font, || {
        let (t, noon) = time(st);
        let date = date(st);
        Parts {
            time: widest(sh, &t, TIME * k, weight(c)),
            noon: if noon.is_empty() { 0.0 } else { sh.measure(noon, TIME * NOON * k, weight(c), None).0.ceil() + 7.0 * k },
            tall: sh.measure(&t, TIME * k, weight(c), None).1.ceil(),
            date: if date.is_empty() {
                (0.0, 0.0)
            } else {
                let m = sh.measure(&date, DATE * k, 400, None);
                (m.0.ceil() + 1.0, m.1.ceil())
            },
        }
    })
}
/// Glass needs some room around what is on it.
fn pad(st: &State, k: f32) -> (f32, f32) {
    if st.cfg.clock.ground == Ground::Off {
        (6.0 * k, 3.0 * k)
    } else {
        (22.0 * k, 10.0 * k)
    }
}
pub fn size(st: &State, sh: &Shared) -> (f32, f32) {
    size_at(st, sh, zoom(st))
}
fn size_at(st: &State, sh: &Shared, k: f32) -> (f32, f32) {
    let more = below(st, sh, k);
    let (x, y) = pad(st, k);
    if st.cfg.clock.face == Face::Analog {
        let d = (DIAL * k).round();
        return if more.1 > 0.0 { (d.max(more.0 + 2.0 * x), d + more.1 + y) } else { (d, d) };
    }
    let p = parts(st, sh, k);
    let date = if p.date.1 > 0.0 { p.date.1 + 4.0 * k } else { 0.0 };
    ((p.time + p.noon).max(p.date.0).max(more.0) + 2.0 * x, p.tall + date + more.1 + 2.0 * y)
}
pub fn radius(st: &State, h: f32) -> f32 {
    let c = &st.cfg.clock;
    let more = !lines(st).is_empty();
    match c.corners {
        _ if c.face == Face::Analog && !more => h / 2.0,
        // Lines of text would stick out of a circle.
        Corners::Round if more => 28.0 * zoom(st),
        Corners::Square => 0.0,
        Corners::Rounded => (h * 0.24).min(28.0 * zoom(st)),
        Corners::Round => h / 2.0,
    }
}

pub fn draw(ui: &mut Ui) {
    paint(ui.p, ui.st, ui.p.area(), zoom(ui.st));
}
fn paint(p: &Painter, st: &State, a: Rect, k: f32) {
    let c = &st.cfg.clock;
    if let Some(b) = back(st) {
        p.fill(a, radius(st, a.h), b);
    }
    // Without glass it needs something to stand out against.
    let shade = (c.ground == Ground::Off).then(|| Color::BLACK.alpha(if ink(st).luminance() > 0.2 { 0.34 } else { 0.0 })).filter(|s| s.a > 0.0);
    p.shared().in_family(&c.font, || {
        let more = below(st, p.shared(), k).1;
        let mut top = a;
        if more > 0.0 {
            let y = pad(st, k).1;
            top = rect(a.x, a.y, a.w, a.h - more - if c.face == Face::Analog { y } else { 0.0 });
            list(p, st, rect(a.x, a.bottom() - more - y, a.w, more), k, shade);
        }
        if c.face == Face::Analog {
            dial(p, st, top.center(DIAL * k, DIAL * k), k, shade)
        } else {
            figures(p, st, top, k, shade)
        }
    });
}
fn list(p: &Painter, st: &State, a: Rect, k: f32, shade: Option<Color>) {
    let mut a = a.inset(pad(st, k).0, 0.0);
    a.cut_top(7.0 * k);
    for (name, what) in lines(st) {
        let r = a.cut_top(LINE * k);
        let w = p.shared().measure(&what, SMALL * k, 600, None).0.ceil() + 1.0;
        let style = |weight, align, color| TextStyle { size: SMALL * k, weight, align, color, wrap: false };
        shaded(k, shade, ink(st), |d, col| {
            // The clock itself is the same everywhere, only the words change sides.
            let (left, right) = if backwards() { (w + 8.0 * k, 0.0) } else { (0.0, r.w - w) };
            let (near, far) = if backwards() { (Align::Right, Align::Left) } else { (Align::Left, Align::Right) };
            p.text(&name, rect(r.x + left, r.y + d, r.w - w - 8.0 * k, r.h), style(400, near, col.alpha(col.a * 0.78)));
            p.text(&what, rect(r.x + right, r.y + d, w, r.h), style(600, far, col));
        });
    }
}
/// The same again underneath, a little lower, wherever it has no glass.
fn shaded(k: f32, shade: Option<Color>, ink: Color, mut draw: impl FnMut(f32, Color)) {
    if let Some(s) = shade {
        for d in [2.4, 1.2] {
            draw(d * k.sqrt(), s);
        }
    }
    draw(0.0, ink);
}
fn figures(p: &Painter, st: &State, a: Rect, k: f32, shade: Option<Color>) {
    let c = &st.cfg.clock;
    let sh = p.shared();
    let (m, (_, y)) = (parts(st, sh, k), pad(st, k));
    let ((t, noon), date) = (time(st), date(st));
    let style = |size: f32, weight, align, color| TextStyle { size, weight, align, color, wrap: false };
    // The figures stand in the middle of their room, and what follows them stays right behind them.
    let real = sh.measure(&t, TIME * k, weight(c), None).0;
    let x = a.x + (a.w - m.time - m.noon) / 2.0 + (m.time - real) / 2.0;
    shaded(k, shade, ink(st), |d, col| {
        p.text(&t, rect(x, a.y + y + d, real + 2.0, m.tall), style(TIME * k, weight(c), Align::Left, col));
        if !noon.is_empty() {
            let r = rect(x + real + 7.0 * k, a.y + y + m.tall * 0.2 + d, m.noon, m.tall * 0.72);
            p.text(noon, r, style(TIME * NOON * k, weight(c), Align::Left, col.alpha(col.a * 0.75)));
        }
        if !date.is_empty() {
            p.text(&date, rect(a.x, a.y + y + m.tall + 4.0 * k + d, a.w, m.date.1), style(DATE * k, 400, Align::Center, col.alpha(col.a * 0.78)));
        }
    });
}
fn dial(p: &Painter, st: &State, a: Rect, k: f32, shade: Option<Color>) {
    let c = &st.cfg.clock;
    let (x, y, r) = (a.cx(), a.cy(), a.w / 2.0);
    let at = |turn: f32, far: f32| {
        let (s, c) = (turn * std::f32::consts::TAU).sin_cos();
        (x + s * far * r, y - c * far * r)
    };
    let thick = match c.weight {
        Weight::Thin => 0.7,
        Weight::Normal => 1.0,
        Weight::Bold => 1.4,
    };
    let text = |s: &str, (x, y): (f32, f32), size: f32, col: Color| {
        let r = rect(x - r, y - size, 2.0 * r, 2.0 * size);
        p.text(s, r, TextStyle { size, weight: weight(c), align: Align::Center, color: col, wrap: false });
    };
    let secs = st.now.rem_euclid(43_200) as f32;
    let down = |(x, y): (f32, f32), d: f32| (x, y + d);
    let date = date(st);
    shaded(k, shade, ink(st), |d, col| {
        for i in 0..12 {
            let turn = i as f32 / 12.0;
            if c.numbers {
                text(&if i == 0 { 12 } else { i }.to_string(), down(at(turn, 0.79), d), 15.0 * k, col);
            } else {
                let long = if i % 3 == 0 { 0.78 } else { 0.85 };
                p.line(down(at(turn, long), d), down(at(turn, 0.91), d), if i % 3 == 0 { 2.6 } else { 1.6 } * thick * k, col.alpha(col.a * if i % 3 == 0 { 0.9 } else { 0.55 }));
            }
        }
        // A long one gets no wider than there is room between the numbers.
        if !date.is_empty() {
            let size = 12.0 * k;
            let w = p.measure(&date, size, weight(c)).max(1.0);
            text(&date, (x, y + r * 0.36 + d), size.min(size * r * 1.04 / w), col.alpha(col.a * 0.7));
        }
        for (turn, far, wide) in [(secs / 43_200.0, 0.47, 5.0), ((secs % 3600.0) / 3600.0, 0.7, 3.4)] {
            p.line((x, y + d), down(at(turn, far), d), wide * thick * k, col);
        }
    });
    if c.seconds {
        // It is the one that stands out, whatever the others are painted in.
        let col = if own(&c.color, st) == Some(st.pal.accent) { ink(st).alpha(0.6) } else { st.pal.accent };
        let turn = st.now.rem_euclid(60) as f32 / 60.0;
        p.line(at(turn + 0.5, 0.14), at(turn, 0.8), 1.6 * thick * k, col);
        p.circle(x, y, 4.0 * thick * k, col);
    } else {
        p.circle(x, y, 4.0 * thick * k, ink(st));
    }
}

/// How it would look, in the middle of `r` and no larger than that.
pub fn preview(ui: &mut Ui, r: Rect) {
    ui.fixed(r, |ui| real(ui, ui.p.area()));
}
fn real(ui: &mut Ui, r: Rect) {
    let st = ui.st;
    match &st.wallpaper {
        Some(b) => ui.p.image(b, r, 16.0, 1.0),
        None => ui.p.fill_gradient(r, 16.0, &[(0.0, rgb(0x3a4a7a)), (1.0, rgb(0xb0688c))], true),
    }
    let whole = size_at(st, ui.p.shared(), 1.0);
    // Larger and smaller ones can be told apart as long as they fit.
    let k = zoom(st).min((r.w - 32.0) / whole.0).min((r.h - 24.0) / whole.1);
    let s = size_at(st, ui.p.shared(), k);
    let q = r.center(s.0, s.1);
    under(ui.p, st, q);
    paint(ui.p, st, q, k);
}
/// What it stands on, where there is no real glass.
pub fn under(p: &mut Painter, st: &State, r: Rect) {
    let c = &st.cfg.clock;
    let round = radius(st, r.h).min(r.h / 2.0);
    if c.ground == Ground::Off {
        return;
    }
    if c.opacity >= 1.0 {
        render::glass(p, st, r, round);
    } else {
        p.fill(r, round, st.pal.tint.0.alpha(st.pal.tint.0.a * c.opacity));
    }
    if c.ground == Ground::Solid {
        p.fill(r, round, st.pal.solid.alpha(c.opacity));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{demo, studio, studio_abroad};
    use smooth_core::i18n;

    fn at(st: &mut State, h: i64, m: i64, s: i64) {
        st.now = Date::new(2026, 12, 24).at(0) + h * 3600 + m * 60 + s;
    }
    #[test]
    fn it_tells_the_time_as_it_was_asked_to() {
        let (_gfx, _queue) = studio();
        let mut st = demo(true, None, None);
        at(&mut st, 21, 5, 7);
        st.cfg.general.clock = Clock::H24;
        assert_eq!(time(&st), ("21:05".into(), ""));
        st.cfg.clock.hours = Clock::H12;
        st.cfg.clock.seconds = true;
        assert_eq!(time(&st), ("9:05:07".into(), "PM"));
        at(&mut st, 0, 30, 0);
        assert_eq!(time(&st), ("12:30:00".into(), "AM"));
        assert_eq!(date(&st), "Thursday, December 24");
        st.cfg.clock.day = Day::Short;
        assert!(date(&st).ends_with(" 24"));
        st.cfg.clock.day = Day::Off;
        assert_eq!(date(&st), "");
    }
    /// It hangs from its right corner: if it were as wide as its figures, it would twitch with every second.
    #[test]
    fn it_keeps_its_size_as_time_goes_on() {
        let (gfx, _queue) = studio();
        let mut st = demo(true, None, None);
        st.cfg.clock.seconds = true;
        for font in ["", "Georgia", "Impact", "No such typeface"] {
            for hours in [Clock::H24, Clock::H12] {
                (st.cfg.clock.font, st.cfg.clock.hours) = (font.into(), hours);
                at(&mut st, 1, 11, 11);
                let first = size(&st, &gfx.shared);
                for (h, m, s) in [(2, 0, 0), (10, 48, 59), (12, 0, 0), (9, 59, 58), (0, 8, 8)] {
                    at(&mut st, h, m, s);
                    let now = size(&st, &gfx.shared);
                    assert!((now.0 - first.0).abs() < 8.0 && now.1 == first.1, "{font} {hours:?} {h}:{m}:{s}: {now:?}, {first:?}");
                    if hours == Clock::H24 {
                        assert_eq!(now, first, "{font} {h}:{m}:{s}");
                    }
                }
            }
        }
    }
    #[test]
    fn everything_on_it_fits_in_every_look_and_language() {
        let (gfx, _queue) = studio_abroad();
        let mut st = demo(true, None, None);
        at(&mut st, 10, 48, 59);
        for l in i18n::locales() {
            i18n::set_language(l.code);
            for face in [Face::Digital, Face::Analog] {
                for ground in [Ground::Glass, Ground::Off] {
                    for day in [Day::Off, Day::Short, Day::Long] {
                        for (font, weight, size_) in [("", Weight::Thin, 0.5), ("Georgia", Weight::Bold, 1.0), ("Consolas", Weight::Normal, 4.0)] {
                            for hours in [Clock::H24, Clock::H12] {
                                st.cfg.clock = Floating { face, ground, day, font: font.into(), weight, size: size_, hours, seconds: true, ..Default::default() };
                                gfx.shared.cut();
                                let s = size(&st, &gfx.shared);
                                gfx.offscreen(s.0.ceil() as u32, s.1.ceil() as u32, 1.0, |p| paint(p, &st, rect(0.0, 0.0, s.0, s.1), size_)).unwrap();
                                let cut = gfx.shared.cut();
                                assert!(cut.is_empty(), "{} {:?}: {cut:?}", l.code, st.cfg.clock);
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn other_cities_and_days_to_come_are_below_the_time() {
        let (gfx, _queue) = studio();
        let mut st = demo(true, None, None);
        at(&mut st, 21, 5, 7);
        let plain = [Face::Digital, Face::Analog].map(|f| {
            st.cfg.clock.face = f;
            size(&st, &gfx.shared)
        });
        assert_eq!(radius(&st, 100.0), 50.0);
        st.cfg.clock.hours = Clock::H24;
        st.cfg.clock.cities = smooth_core::cities::find("tokyo").into_iter().map(|c| c.0).chain([City { name: "Atlantis".into(), zone: "Atlantis Standard Time".into() }]).collect();
        let on = |d| Ahead { name: "Holiday".into(), on: Date::new(2026, 12, d) };
        st.cfg.clock.days = vec![on(23), on(24), on(25), on(31)];
        let all = lines(&st);
        assert!(all[0].0 == "Tokyo" && all[0].1.contains(':'), "{all:?}");
        assert_eq!(all[1..].iter().map(|l| l.1.as_str()).collect::<Vec<_>>(), ["Today", "1 day", "7 days"], "what is over is gone, and so is a city that Windows does not know");
        for (f, plain) in [Face::Digital, Face::Analog].into_iter().zip(plain) {
            st.cfg.clock.face = f;
            let s = size(&st, &gfx.shared);
            assert!(s.1 > plain.1 + 4.0 * LINE && s.0 >= plain.0);
            assert!(radius(&st, s.1) < s.1 / 2.0);
            gfx.shared.cut();
            gfx.offscreen(s.0.ceil() as u32, s.1.ceil() as u32, 1.0, |p| paint(p, &st, rect(0.0, 0.0, s.0, s.1), 1.0)).unwrap();
            assert_eq!(gfx.shared.cut(), Vec::<String>::new());
        }
    }
    #[test]
    fn it_can_be_read_on_a_colour_of_ones_own() {
        let (_gfx, _queue) = studio();
        let mut st = demo(true, None, None);
        for back in ["#ffffff", "#000000", "#facc15", "#1e3a8a", "accent"] {
            st.cfg.clock.back = back.into();
            assert!(ink(&st).contrast(super::back(&st).unwrap().alpha(1.0)) >= 4.5, "{back}");
        }
        st.cfg.clock.color = "#ff8800".into();
        assert_eq!(ink(&st).hex(), "#ff8800", "what was chosen counts");
        st.cfg.clock.ground = Ground::Off;
        assert_eq!(super::back(&st), None, "there is nothing to paint");
    }
}
