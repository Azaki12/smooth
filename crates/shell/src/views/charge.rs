//! The floating battery: how full it is, and how long it lasts. An island like those on the bar, for whoever wants to see it everywhere.
use super::bar::PILL_H;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::i18n::{listed, percent, span, tr};
use smooth_core::rect;
use smooth_platform::power::Battery;

const PAD: f32 = 16.0;
const PICTURE: (f32, f32) = (32.0, 17.0);
const GAP: f32 = 10.0;
/// How much larger or smaller it can be pulled.
pub const ZOOM: (f32, f32) = (0.6, 3.0);

/// What there is to say besides how full it is.
pub fn state(b: &Battery) -> String {
    match b.minutes {
        _ if b.charging => tr("Charging").into(),
        _ if b.plugged => tr("Plugged in").into(),
        Some(m) => tr("{} left").replace("{}", &span(m as i64 * 60)),
        None => String::new(),
    }
}
/// The figure, and what stands behind it. A dash when nobody knows.
fn says(st: &State) -> (String, String) {
    let Some(b) = &st.battery else { return ("–".into(), String::new()) };
    (percent(b.percent), if st.cfg.battery.time { state(b) } else { String::new() })
}
/// For those who cannot see it.
pub fn spoken(st: &State) -> String {
    let (much, more) = says(st);
    let name = format!("{} {much}", tr("Battery"));
    if more.is_empty() {
        name
    } else {
        listed(&name, &more)
    }
}
fn colour(b: &Battery, c: &Palette) -> Color {
    match b.percent {
        _ if b.plugged => c.good,
        0..=10 => c.bad,
        11..=20 => c.warn,
        _ if b.saver => c.warn,
        _ => c.good,
    }
}
pub fn size(st: &State, sh: &Shared) -> (f32, f32) {
    let (much, more) = says(st);
    let more = if more.is_empty() { 0.0 } else { GAP + sh.measure(&more, 13.0, 400, None).0.ceil() + 1.0 };
    (PAD * 2.0 + PICTURE.0 + GAP + sh.measure(&much, 15.0, 600, None).0.ceil() + 1.0 + more, PILL_H)
}
pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, 0.0);
    let r = a.cut_left(PICTURE.0).center(PICTURE.0, PICTURE.1);
    a.cut_left(GAP);
    let body = rect(r.x, r.y, r.w - 3.5, r.h);
    ui.p.stroke(body.inset(0.75, 0.75), 5.0, 1.5, c.dim);
    ui.p.fill(rect(body.right() + 1.0, r.cy() - 3.0, 2.5, 6.0), 1.2, c.dim);
    if let Some(b) = &st.battery {
        let room = body.inset(3.0, 3.0);
        // Even the last bit of it can be seen.
        let w = (room.w * b.percent.min(100) as f32 / 100.0).max(2.5);
        ui.p.fill(rect(room.x, room.y, w, room.h), (w / 2.0).min(2.8), colour(b, &c));
        if b.plugged {
            // Dark around it, so that it is seen on the full part and on the empty one.
            for (d, col) in [(0.8, rgb(0x101014).alpha(0.75)), (0.0, Color::WHITE)] {
                ui.p.icon(g::BOLT, body.offset(0.0, d), 11.0, col);
            }
        }
    }
    let (much, more) = says(st);
    let w = ui.p.measure(&much, 15.0, 600).ceil() + 1.0;
    ui.text(&much, a.cut_left(w), 15.0, 600, c.text);
    if !more.is_empty() {
        a.cut_left(GAP);
        ui.text(&more, a, 13.0, 400, c.dim);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{demo, studio_abroad};
    #[test]
    fn it_says_how_full_it_is_in_every_language() {
        let (gfx, _queue) = studio_abroad();
        let mut st = demo(true, None, None);
        for l in smooth_core::i18n::locales() {
            smooth_core::i18n::set_language(l.code);
            for time in [true, false] {
                st.cfg.battery.time = time;
                for (percent, charging, plugged, minutes) in [(100, false, true, None), (64, true, true, None), (18, false, false, Some(47)), (7, false, false, None), (88, false, false, Some(1439))] {
                    st.battery = Some(Battery { percent, charging, plugged, saver: false, minutes });
                    let s = size(&st, &gfx.shared);
                    assert!(s.0 < 330.0, "{}: {s:?}", l.code);
                    gfx.shared.cut();
                    let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };
                    gfx.offscreen(s.0 as u32, s.1 as u32, 1.0, |q| draw(&mut Ui::new(q, &st, ctx))).unwrap();
                    assert_eq!(gfx.shared.cut(), Vec::<String>::new(), "{}", l.code);
                }
            }
        }
        smooth_core::i18n::set_language("en");
        st.cfg.battery.time = true;
        st.battery = Some(Battery { percent: 18, charging: false, plugged: false, saver: false, minutes: Some(47) });
        assert_eq!(says(&st), ("18 %".replace(' ', if percent(18).contains(' ') { " " } else { "" }), tr("{} left").replace("{}", &span(47 * 60))));
        assert_eq!(spoken(&st), format!("Battery {}, {}", percent(18), says(&st).1));
        st.battery = None;
        assert_eq!(says(&st), ("–".into(), String::new()));
    }
    #[test]
    fn it_warns_before_it_is_empty() {
        let st = demo(true, None, None);
        let c = &st.pal;
        let of = |percent, plugged| colour(&Battery { percent, charging: plugged, plugged, saver: false, minutes: None }, c);
        assert_eq!([of(5, false), of(15, false), of(60, false), of(5, true)], [c.bad, c.warn, c.good, c.good]);
    }
}
