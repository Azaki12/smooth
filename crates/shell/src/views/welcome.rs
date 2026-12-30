//! The first run: three short questions, and then three cards with what one would not find by oneself.
use crate::state::*;
use crate::ui::*;
use smooth_core::config::Theme;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

pub const SIZE: (f32, f32) = (520.0, 400.0);
/// The cards begin here, for those who only want to see them again.
pub const TOUR: u8 = 3;
pub const LAST: u8 = 5;

pub fn draw(ui: &mut Ui, step: u8) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(34.0, 30.0);
    let mut foot = a.cut_bottom(40.0);
    for i in 0..=LAST {
        let on = i == step;
        ui.p.fill(rect(foot.x + i as f32 * 14.0 + if i > step { 14.0 } else { 0.0 }, foot.cy() - 3.5, if on { 21.0 } else { 7.0 }, 7.0), 3.5, if on { c.accent } else { c.track });
    }
    let next = foot.cut_right(140.0);
    match step {
        0 => {
            mark(ui, rect(a.x, a.y, 44.0, 44.0));
            a.cut_top(62.0);
            ui.text(&tr("This is {}").replace("{}", smooth_core::APP), a.cut_top(36.0), 26.0, 600, c.text);
            a.cut_top(6.0);
            let h = ui.para(tr("A floating bar instead of the taskbar, and one pill in the middle that turns into whatever you need: music, search, notes, a timer."), a, 14.0, c.dim);
            a.cut_top(h + 20.0);
            for (gl, t) in [
                (g::KEYBOARD, tr("The Windows key opens Start and search")),
                (g::SHIELD, tr("No account, no tracking, everything stays on this PC")),
                (g::RESTART, tr("Quit at any time and your taskbar comes back")),
            ] {
                let mut r = a.cut_top(30.0);
                ui.p.icon(gl, r.cut_left(20.0), 15.0, c.accent);
                r.cut_left(12.0);
                ui.text(t, r, 13.5, 400, c.text);
            }
            ui.button(next, None, tr("Continue"), Kind::Primary, Act::Open(What::Welcome(1)));
        }
        1 => {
            head(ui, &mut a, tr("How should it look?"), tr("You can change all of this later in settings."));
            ui.text(tr("Theme"), a.cut_top(26.0), 12.5, 600, c.dim);
            let t = st.cfg.look.theme;
            let set = |t: Theme| Act::Set(Change::new(move |c| c.look.theme = t));
            ui.segments(
                a.cut_top(42.0),
                &[(tr("Dark").into(), t == Theme::Dark, set(Theme::Dark)), (tr("Light").into(), t == Theme::Light, set(Theme::Light)), (tr("Like Windows").into(), t == Theme::Auto, set(Theme::Auto))],
            );
            a.cut_top(14.0);
            ui.text(tr("Place on the screen"), a.cut_top(26.0), 12.5, 600, c.dim);
            ui.segments(a.cut_top(42.0), &super::customize::edges(st.cfg.bar.edge));
            ui.button(foot.cut_right(110.0).inset(6.0, 0.0), None, tr("Back"), Kind::Quiet, Act::Open(What::Welcome(0)));
            ui.button(next, None, tr("Continue"), Kind::Primary, Act::Open(What::Welcome(2)));
        }
        2 => {
            head(ui, &mut a, tr("How deep should it go?"), tr("Everything here can be undone with one click."));
            let g = &st.cfg.general;
            type Row<'a> = (&'a str, &'a str, bool, Act);
            let rows: [Row; 3] = [
                (tr("Replace the taskbar"), tr("The Windows taskbar hides while this runs"), g.replace_taskbar, Act::Set(Change::new(|c| c.general.replace_taskbar ^= true))),
                (tr("Windows key and Alt+Tab"), tr("Open Start and the window switcher from here"), g.win_key && g.alt_tab, {
                    let on = !(g.win_key && g.alt_tab);
                    Act::Set(Change::new(move |c| (c.general.win_key, c.general.alt_tab) = (on, on)))
                }),
                (tr("Start with Windows"), tr("Be there right after signing in"), st.autostart, Act::Autostart(!st.autostart)),
            ];
            for (t, s, on, act) in rows {
                let r = a.cut_top(60.0).inset(0.0, 4.0);
                ui.card(r);
                let pad = 16.0;
                let q = r.inset(pad, 0.0);
                ui.text(t, rect(q.x, q.y + 7.0, q.w - 60.0, 20.0), 13.5, 600, c.text);
                ui.text(s, rect(q.x, q.y + 27.0, q.w - 60.0, 18.0), 12.0, 400, c.dim);
                ui.toggle(r, pad, 16.0, on, t, act);
            }
            ui.button(foot.cut_right(110.0).inset(6.0, 0.0), None, tr("Back"), Kind::Quiet, Act::Open(What::Welcome(1)));
            ui.button(next, None, tr("Continue"), Kind::Primary, Act::Open(What::Welcome(TOUR)));
        }
        _ => {
            let last = step >= LAST;
            match step {
                TOUR => {
                    head(ui, &mut a, tr("Put it where you want it"), tr("Everything on the bar can be moved."));
                    tips(
                        ui,
                        a,
                        &[
                            (g::MOVE, tr("Hold a part of the bar until it shakes"), tr("Then drag it along, or onto another one to stack them")),
                            (g::UNDO, tr("Ctrl+Z takes back a wrong move"), tr("As long as the bar is being arranged")),
                            (g::SNAP, tr("Drag the preview of a window"), tr("Onto a part of the small screen, and it fills that part")),
                            (g::SETTINGS, tr("Click the bar with the right button"), tr("For the settings, profiles, and all of this again")),
                        ],
                    );
                }
                4 => {
                    head(ui, &mut a, tr("Copy once, use it often"), tr("Win+V shows what you copied."));
                    tips(
                        ui,
                        a,
                        &[
                            (g::PASTE, tr("A click puts it where you are writing"), tr("With the right button also as plain text, or in capitals")),
                            (g::NOTE, tr("Snippets"), tr("Texts you type often, each under a name of its own")),
                            (g::TEXT, tr("Words in a picture"), tr("They can be copied too, all of them or the ones you choose")),
                            (g::WINDOW, tr("Keep it open"), tr("The list floats beside your work until you put it away")),
                        ],
                    );
                }
                _ => {
                    head(ui, &mut a, tr("Always in sight"), tr("These float above your windows. Drag them, resize them, fold them."));
                    let all = [
                        (g::CLOCK, tr("Floating clock"), tr("With other cities and days to count down to"), st.cfg.clock.show, super::settings::show_clock(st)),
                        (g::PASTE, tr("Floating clipboard"), tr("What you copied, and your snippets"), st.cfg.board.show, super::settings::show_board(st)),
                        (g::NOTE, tr("Sticky notes"), tr("Cards to write on that stay on the screen"), st.cfg.stickies.show, super::settings::show_stickies(st)),
                    ];
                    for (gl, t, s, on, act) in all {
                        let r = a.cut_top(60.0).inset(0.0, 4.0);
                        ui.card(r);
                        tip(ui, r.inset(16.0, 0.0), 60.0, gl, t, s);
                        ui.toggle(r, 16.0, 16.0, on, t, act);
                    }
                }
            }
            if step > TOUR || !st.cfg.general.welcomed {
                ui.button(foot.cut_right(110.0).inset(6.0, 0.0), None, tr("Back"), Kind::Quiet, Act::Open(What::Welcome(step - 1)));
            }
            let (label, act) = if last { (tr("Done"), Act::Close) } else { (tr("Continue"), Act::Open(What::Welcome(step + 1))) };
            ui.button(next, None, label, Kind::Primary, act);
        }
    }
}
/// Something worth knowing.
fn tip(ui: &mut Ui, r: Rect, less: f32, glyph: char, title: &str, sub: &str) {
    let c = ui.c;
    let y = r.cy() - 20.0;
    ui.p.icon(glyph, rect(r.x, r.y, 20.0, r.h), 17.0, c.accent);
    ui.text(title, rect(r.x + 34.0, y, r.w - 34.0 - less, 20.0), 13.5, 600, c.text);
    ui.text(sub, rect(r.x + 34.0, y + 20.0, r.w - 34.0 - less, 18.0), 12.0, 400, c.dim);
}
fn tips(ui: &mut Ui, mut a: Rect, all: &[(char, &str, &str)]) {
    for (gl, t, s) in all {
        tip(ui, a.cut_top(52.0), 0.0, *gl, t, s);
    }
}
fn head(ui: &mut Ui, a: &mut Rect, title: &str, sub: &str) {
    ui.text(title, a.cut_top(36.0), 24.0, 600, ui.c.text);
    ui.text(sub, a.cut_top(24.0), 13.5, 400, ui.c.dim);
    a.cut_top(18.0);
}
/// The mark of the app: four drops around a point.
pub fn mark(ui: &Ui, r: Rect) {
    let c = ui.c;
    let (s, gap) = (r.w * 0.46, r.w * 0.08);
    for (i, col) in [c.accent, c.accent.mix(c.text, 0.55), c.accent.mix(c.text, 0.55), c.accent].into_iter().enumerate() {
        ui.p.fill(rect(r.x + (i % 2) as f32 * (s + gap), r.y + (i / 2) as f32 * (s + gap), s, s), s * 0.38, col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{demo, studio_abroad};
    use smooth_core::i18n;

    #[test]
    fn it_fits_in_every_language_and_leads_to_its_end() {
        let (gfx, _queue) = studio_abroad();
        let mut st = demo(true, None, None);
        for l in i18n::locales() {
            i18n::set_language(l.code);
            for welcomed in [false, true] {
                st.cfg.general.welcomed = welcomed;
                for step in 0..=LAST {
                    let mut out = Out::default();
                    gfx.shared.cut();
                    let ctx = Ctx { apps: 0, monitor: 1, w: 1920.0, h: 1080.0 };
                    gfx.offscreen(SIZE.0 as u32, SIZE.1 as u32, 1.0, |q| {
                        let mut ui = Ui::new(q, &st, ctx);
                        draw(&mut ui, step);
                        out = ui.out;
                    })
                    .unwrap();
                    assert_eq!(gfx.shared.cut(), Vec::<String>::new(), "{} {step}", l.code);
                    let to = if step < LAST { Act::Open(What::Welcome(step + 1)) } else { Act::Close };
                    assert_eq!(out.spots.last().unwrap().act, to);
                    // Whoever only wants to see the cards again is not asked the questions again.
                    let back = out.spots.iter().any(|s| step > 0 && s.act == Act::Open(What::Welcome(step - 1)));
                    assert_eq!(back, step > 0 && !(welcomed && step == TOUR));
                }
            }
        }
    }
}
