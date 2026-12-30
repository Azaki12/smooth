//! Putting the bar together. While this is open, the islands can be dragged.
use super::settings::{island_name, share_says, shares};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::config::{Bar, Config, Edge, Island, Share};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const W: f32 = 560.0;
/// With one more column, where there is less height.
const WIDE: f32 = 780.0;
const PAD: f32 = 26.0;
const ROW: f32 = 44.0;

/// What can be left out. The tray icons are chosen one by one, elsewhere.
fn loose() -> impl Iterator<Item = Island> {
    Island::ALL.iter().copied().filter(|i| !i.fixed() && *i != Island::Tray)
}
fn hint() -> String {
    [tr("Drag the islands wherever you want them."), tr("Hold one over another to stack them."), tr("Pull one by its end to make it longer or shorter.")].join(" ")
}
/// The same in short, for a line that is there while everything shakes.
fn moving() -> &'static str {
    tr("Drag what you want to move, or pull an island by its end. Over another island it is stacked, and an app dropped on another one makes a folder.")
}
fn tall(sh: &Shared, w: f32, columns: usize) -> f32 {
    let rows = loose().count().div_ceil(columns) as f32 * ROW;
    let hint = sh.measure(&hint(), 13.5, 400, Some(w - 2.0 * PAD)).1;
    2.0 * PAD + 38.0 + hint + 14.0 + 26.0 + 42.0 + 14.0 + 34.0 + 42.0 + 14.0 + 26.0 + rows + 16.0 + 38.0
}
/// How many of what can be on the bar stand next to each other.
fn columns(sh: &Shared, ctx: Ctx) -> usize {
    if tall(sh, W, 2) > ctx.h - 90.0 && ctx.w - 24.0 >= WIDE {
        3
    } else {
        2
    }
}
pub fn size(sh: &Shared, ctx: Ctx) -> (f32, f32) {
    let n = columns(sh, ctx);
    let w = if n == 3 { WIDE } else { W }.min(ctx.w - 24.0);
    (w, tall(sh, w, n).min(ctx.h - 90.0).ceil())
}
/// The places the bar can be at, with what they are called.
pub fn edges(now: Edge) -> [(String, bool, Act); 4] {
    [(tr("Bottom"), Edge::Bottom), (tr("Top"), Edge::Top), (tr("Left"), Edge::Left), (tr("Right"), Edge::Right)]
        .map(|(l, e)| (l.into(), e == now, Act::Set(Change::new(move |c: &mut Config| c.bar.edge = e))))
}

/// Two arrows, for the step before and the one after.
const STEPS: f32 = 72.0;
fn steps(ui: &mut Ui, r: Rect) {
    let can = ui.st.undo.can();
    for (r, (can, glyph, label, act)) in r.columns(2, 4.0).into_iter().zip([(can.0, g::UNDO, tr("Undo"), Act::Undo), (can.1, g::REDO, tr("Redo"), Act::Redo)]) {
        let r = r.center(32.0, 32.0);
        if can {
            ui.icon_button(r, glyph, label, act).tip = Some(label.into());
        } else {
            ui.p.icon(glyph, r, 15.0, ui.c.faint.alpha(0.4));
        }
    }
}
/// What is left for the words in a line with two buttons, and how wide those are.
fn line_parts(sh: &Shared, ctx: Ctx) -> (f32, [f32; 2]) {
    let buttons = [tr("Customize"), tr("Done")].map(|l| sh.measure(l, 13.0, 600, None).0.ceil() + 36.0);
    let most = ctx.w - 24.0 - 20.0 - 20.0 - 8.0 - 12.0 - STEPS - 8.0 - buttons[0] - buttons[1];
    (sh.measure(moving(), 13.5, 400, None).0.ceil().min(most).max(80.0) + 2.0, buttons)
}
pub fn line_size(sh: &Shared, ctx: Ctx) -> (f32, f32) {
    let (text, [a, b]) = line_parts(sh, ctx);
    (20.0 + text + 20.0 + STEPS + 8.0 + a + 8.0 + b + 12.0, sh.measure(moving(), 13.5, 400, Some(text)).1.max(34.0).ceil() + 24.0)
}
pub fn line(ui: &mut Ui) {
    let sh = ui.p.shared();
    let (text, buttons) = line_parts(sh, ui.ctx);
    let mut a = ui.p.area().inset(12.0, 12.0);
    let row = |r: Rect| r.center(r.w, 34.0);
    ui.button(row(a.cut_right(buttons[1])), None, tr("Done"), Kind::Primary, Act::Close);
    a.cut_right(8.0);
    ui.button(row(a.cut_right(buttons[0])), None, tr("Customize"), Kind::Normal, Act::Open(What::Customize));
    a.cut_right(8.0);
    let r = row(a.cut_right(STEPS));
    steps(ui, r);
    let h = sh.measure(moving(), 13.5, 400, Some(text)).1;
    ui.para(moving(), rect(a.x + 8.0, a.cy() - h / 2.0, text, h), 13.5, ui.c.dim);
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let bar = &st.cfg.bar;
    let n_columns = columns(ui.p.shared(), ui.ctx);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut foot = a.cut_bottom(38.0);
    let mut head = a.cut_top(38.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    head.cut_right(8.0);
    let r = head.cut_right(STEPS).center(STEPS, 32.0);
    steps(ui, r);
    ui.text(tr("Customize the bar"), rect(head.x, head.y, head.w, 30.0), 21.0, 600, c.text);
    let h = ui.para(&hint(), a, 13.5, c.dim);
    a.cut_top(h + 14.0);
    ui.text(tr("Place on the screen"), a.cut_top(26.0), 12.5, 600, c.dim);
    ui.segments(a.cut_top(42.0), &edges(bar.edge));
    a.cut_top(14.0);
    let mut line = a.cut_top(34.0).inset(0.0, 2.0);
    if bar.share != Share::Even {
        // How far apart, next to what it is about.
        let says = format!("{} px", bar.gap as u32);
        ui.right(&says, line.cut_right(44.0), 12.5, 400, c.text);
        let r = line.cut_right(150.0);
        ui.slider(rect(r.x, r.cy() - 14.0, r.w, 28.0), (bar.gap - Bar::GAP_MIN) / (Bar::GAP_MAX - Bar::GAP_MIN), None, tr("Distance"), Slide::Gap);
        line.cut_right(10.0);
    }
    ui.text(tr("Space between the islands"), line, 12.5, 600, c.dim);
    ui.segments(a.cut_top(42.0), &shares(bar.share).map(|(l, on, f)| (l.into(), on, Act::Set(f))));
    if let [.., one, two, three, four] = &mut ui.out.spots[..] {
        for (s, how) in [one, two, three, four].into_iter().zip([Share::Middle, Share::Balanced, Share::Even, Share::Free]) {
            s.tip = Some(share_says(how).into());
        }
    }
    a.cut_top(14.0);
    ui.text(tr("What is on the bar"), a.cut_top(26.0), 12.5, 600, c.dim);
    let part = (a.w - 8.0 * (n_columns - 1) as f32) / n_columns as f32;
    for (n, i) in loose().enumerate() {
        let r = rect(a.x + (n % n_columns) as f32 * (part + 8.0), a.y + (n / n_columns) as f32 * ROW, part, ROW - 6.0);
        let on = bar.order.contains(&i);
        ui.card(r);
        ui.text(island_name(i), rect(r.x + 14.0, r.y, r.w - 66.0, r.h), 13.0, 400, c.text);
        ui.toggle(r, 12.0, 14.0, on, island_name(i), Act::Set(Change::new(move |c: &mut Config| c.bar.show(i, !on))));
    }
    ui.button(foot.cut_right(130.0), None, tr("Done"), Kind::Primary, Act::Close);
    let l = tr("Put everything back");
    let w = ui.p.measure(l, 13.0, 600).ceil() + 32.0;
    ui.button(foot.cut_left(w), None, l, Kind::Normal, Act::Set(Change::new(|c: &mut Config| c.bar.arrange_again())));
}
