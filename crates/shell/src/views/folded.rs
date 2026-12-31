//! What a floating window is while it is folded: a small island, made like those on the bar.
use super::bar;
use crate::state::*;
use crate::ui::*;
use crate::win::Role as Window;
use smooth_compose::painter::Shared;
use smooth_core::color::{rgb, Color};
use smooth_core::i18n::tr;
use smooth_core::stickies::COLOURS;
use smooth_core::{rect, Rect};

pub const H: f32 = bar::PILL_H;
const ICON: f32 = 28.0;
const EDGE: f32 = (H - ICON) / 2.0;
const TEXT: f32 = 13.5;

/// What it says beside its picture: whether Smooth runs, or how much is in it. Nothing of what was copied or written.
fn says(st: &State, w: Window) -> String {
    let n = match w {
        Window::Board => st.stash.items.len(),
        Window::Notes => st.stickies.now(st.today()).count(),
        _ if st.desk.busy.is_some() => return tr("One moment…").into(),
        _ => return tr(if st.desk.running { "Running" } else { "Stopped" }).into(),
    };
    if n == 0 {
        String::new()
    } else {
        n.to_string()
    }
}
pub fn size(st: &State, sh: &Shared, w: Window) -> (f32, f32) {
    let said = says(st, w);
    (if said.is_empty() { H } else { (EDGE + ICON + 9.0 + sh.measure(&said, TEXT, 600, None).0 + EDGE + 8.0).ceil() }, H)
}
pub fn draw(ui: &mut Ui, w: Window) {
    let (st, c, all) = (ui.st, ui.c, ui.p.area());
    let mut a = all.inset(EDGE, 0.0);
    let r = a.cut_left(ICON).center(ICON, ICON);
    let said = says(st, w);
    let (name, detail) = match w {
        Window::Board => {
            clipboard(ui, r);
            (tr("Floating clipboard"), said.clone())
        }
        Window::Notes => {
            notes(ui, r);
            (tr("Sticky notes"), said.clone())
        }
        _ => {
            super::welcome::mark(ui, r.center(23.0, 23.0));
            // As on the picture of a person: whether it is there.
            ui.p.circle(r.right() - 3.0, r.bottom() - 4.0, 4.5, if st.desk.running { c.good } else { c.warn });
            (tr("Open the small widget"), tr(if st.desk.running { "Smooth is running" } else { "Smooth is stopped" }).to_string())
        }
    };
    if !said.is_empty() {
        a.cut_left(9.0);
        ui.text(&said, rect(a.x, a.y, all.right() - a.x, a.h), TEXT, 600, c.text);
    }
    let s = ui.spot(all, name, H / 2.0, Act::Fold(false));
    s.tip = Some(if w == Window::Widget { detail.clone() } else { name.into() });
    s.detail = detail;
    s.alt = Act::Open(What::Menu(Menu::Floating(w)));
}

fn lines(ui: &Ui, x: f32, y: f32, step: f32, long: &[f32], ink: Color) {
    for (i, w) in long.iter().enumerate() {
        ui.p.fill(rect(x, y + i as f32 * step, *w, 1.8), 0.9, ink);
    }
}
fn clipboard(ui: &Ui, r: Rect) {
    let p = &ui.p;
    p.fill_gradient(rect(r.x + 3.0, r.y + 3.0, 22.0, 24.0), 5.0, &[(0.0, rgb(0xf6b04a)), (1.0, rgb(0xd97a26))], false);
    p.fill_gradient(rect(r.x + 6.0, r.y + 7.5, 16.0, 16.5), 2.5, &[(0.0, rgb(0xffffff)), (1.0, rgb(0xe4e9f2))], false);
    p.fill_gradient(rect(r.x + 9.0, r.y + 0.8, 10.0, 6.4), 2.6, &[(0.0, rgb(0xdfe5ee)), (1.0, rgb(0x9aa5b8))], false);
    lines(ui, r.x + 8.8, r.y + 11.0, 4.0, &[10.4, 10.4, 6.4], rgb(0x7d889b));
}
fn notes(ui: &Ui, r: Rect) {
    let shade = |n: usize, by: f32| rgb(COLOURS[n % COLOURS.len()]).mix(rgb(0), by);
    let card = |r: Rect, n: usize| ui.p.fill_gradient(r, 4.5, &[(0.0, shade(n, 0.0)), (1.0, shade(n, 0.14))], false);
    card(rect(r.x + 8.0, r.y + 1.5, 18.5, 18.5), 1);
    // A thin edge between the two.
    ui.p.fill(rect(r.x + 0.8, r.y + 6.8, 21.4, 21.4), 5.6, rgb(0).alpha(0.35));
    card(rect(r.x + 1.5, r.y + 7.5, 20.0, 20.0), 0);
    lines(ui, r.x + 5.5, r.y + 12.5, 4.2, &[12.0, 12.0, 7.0], shade(0, 0.55));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{demo, stage_board, stage_desk, stage_stickies, studio_abroad};
    #[test]
    fn it_is_as_long_as_what_it_says_in_every_language() {
        let (gfx, _queue) = studio_abroad();
        for l in smooth_core::i18n::locales() {
            smooth_core::i18n::set_language(l.code);
            let mut st = demo(true, None, None);
            stage_desk(&mut st);
            stage_board(&mut st);
            stage_stickies(&mut st);
            for w in [Window::Widget, Window::Board, Window::Notes] {
                for some in [true, false] {
                    if !some {
                        (st.stash, st.stickies, st.desk.running) = Default::default();
                    }
                    let s = size(&st, &gfx.shared, w);
                    assert!((H..200.0).contains(&s.0) && (some || w == Window::Widget || s.0 == H), "{}: {s:?}", l.code);
                    gfx.shared.cut();
                    let mut out = Out::default();
                    let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };
                    gfx.offscreen(s.0 as u32, s.1 as u32, 1.0, |q| {
                        let mut ui = Ui::new(q, &st, ctx);
                        draw(&mut ui, w);
                        out = ui.out;
                    })
                    .unwrap();
                    assert_eq!((gfx.shared.cut(), out.spots.len()), (vec![], 1), "{}", l.code);
                }
            }
        }
    }
}
