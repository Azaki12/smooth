//! Putting the bar together. While this is open, the islands can be dragged.
use super::settings::island_name;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::config::{Config, Edge, Island};
use smooth_core::i18n::tr;
use smooth_core::rect;

const W: f32 = 560.0;
const PAD: f32 = 26.0;
const ROW: f32 = 44.0;

/// What can be left out. The tray icons are chosen one by one, elsewhere.
fn loose() -> impl Iterator<Item = Island> {
    Island::ALL.iter().copied().filter(|i| !i.fixed() && *i != Island::Tray)
}
fn hint() -> &'static str {
    tr("Drag the islands along the bar: to the middle, or to either end.")
}
pub fn size(sh: &Shared, ctx: Ctx) -> (f32, f32) {
    let w = W.min(ctx.w - 24.0);
    let rows = loose().count().div_ceil(2) as f32 * ROW;
    let h = 2.0 * PAD + 38.0 + sh.measure(hint(), 13.5, 400, Some(w - 2.0 * PAD)).1 + 14.0 + 26.0 + 42.0 + 14.0 + 26.0 + rows + 16.0 + 38.0;
    (w, h.min(ctx.h - 90.0).ceil())
}
/// The places the bar can be at, with what they are called.
pub fn edges(now: Edge) -> [(String, bool, Act); 4] {
    [(tr("Bottom"), Edge::Bottom), (tr("Top"), Edge::Top), (tr("Left"), Edge::Left), (tr("Right"), Edge::Right)]
        .map(|(l, e)| (l.into(), e == now, Act::Set(Change::new(move |c: &mut Config| c.bar.edge = e))))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let bar = &st.cfg.bar;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut foot = a.cut_bottom(38.0);
    let mut head = a.cut_top(38.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.text(tr("Customize the bar"), rect(head.x, head.y, head.w, 30.0), 21.0, 600, c.text);
    let h = ui.para(hint(), a, 13.5, c.dim);
    a.cut_top(h + 14.0);
    ui.text(tr("Place on the screen"), a.cut_top(26.0), 12.5, 600, c.dim);
    ui.segments(a.cut_top(42.0), &edges(bar.edge));
    a.cut_top(14.0);
    ui.text(tr("What is on the bar"), a.cut_top(26.0), 12.5, 600, c.dim);
    let half = (a.w - 8.0) / 2.0;
    for (n, i) in loose().enumerate() {
        let r = rect(a.x + (n % 2) as f32 * (half + 8.0), a.y + (n / 2) as f32 * ROW, half, ROW - 6.0);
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
