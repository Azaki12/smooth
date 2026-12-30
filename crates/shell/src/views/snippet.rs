//! Writing a snippet: what it is called, and its text.
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::rect;

const SIZE: (f32, f32) = (560.0, 440.0);
const PAD: f32 = 24.0;
const TEXT: f32 = 14.0;
/// Around the text, inside the place it is written in.
const EDGE: f32 = 12.0;

pub fn size(ctx: Ctx) -> (f32, f32) {
    (SIZE.0.min(ctx.w - 24.0), SIZE.1.min(ctx.h - 24.0))
}
pub fn title(id: u64) -> &'static str {
    if id == 0 {
        tr("New snippet")
    } else {
        tr("Edit the snippet")
    }
}
pub fn draw(ui: &mut Ui, id: u64) {
    let c = ui.c;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(34.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.text(title(id), head, 19.0, 600, c.text);
    a.cut_top(10.0);
    ui.field(a.cut_top(42.0), Field::SnippetName, tr("Name, such as: address"), Some(g::EDIT), 14.0);
    a.cut_top(10.0);
    let mut foot = a.cut_bottom(38.0);
    a.cut_bottom(14.0);
    ui.p.fill(a, 14.0, if ui.st.field == Some(Field::Snippet) { c.raised } else { c.well });
    let inside = a.inset(EDGE, EDGE - 2.0);
    ui.out.body = Some((inside, lines_tall(ui.p.shared(), ui.st, Field::Snippet, inside.w, TEXT).max(inside.h)));

    let save = tr("Save");
    let w = ui.p.measure(save, 13.0, 600).max(60.0).ceil() + 44.0;
    ui.button(foot.cut_right(w), None, save, Kind::Primary, Act::Submit(Field::Snippet));
    foot.cut_right(12.0);
    let hint = tr("Win+V finds it by its name.");
    let h = ui.p.height(hint, 12.0, 400, foot.w).min(foot.h);
    ui.para(hint, rect(foot.x + 2.0, foot.cy() - h / 2.0, foot.w - 2.0, h), 12.0, c.faint);
}
pub fn body(ui: &mut Ui) {
    let a = ui.p.area();
    ui.edit_lines(a, Field::Snippet, tr("The text it stands for"), TEXT);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{demo, stage_snippets, studio, studio_abroad};
    use smooth_compose::Gfx;
    use smooth_core::i18n;

    const SCREEN: Ctx = Ctx { apps: 0, monitor: 1, w: 1920.0, h: 1080.0 };
    fn seen(gfx: &Gfx, st: &State, id: u64) -> (Out, Out) {
        let s = size(SCREEN);
        let (mut out, mut inner) = (Out::default(), Out::default());
        gfx.offscreen(s.0 as u32, s.1 as u32, 1.0, |q| {
            let mut ui = Ui::new(q, st, SCREEN);
            draw(&mut ui, id);
            out = ui.out;
            let (r, h) = out.body.unwrap();
            q.inner(rect(r.x, r.y, r.w, h), |q| {
                let mut ui = Ui::new(q, st, SCREEN);
                body(&mut ui);
                inner = ui.out;
            });
        })
        .unwrap();
        (out, inner)
    }
    #[test]
    fn the_text_has_a_caret_and_grows_with_its_lines() {
        let (gfx, _queue) = studio();
        let mut st = demo(true, None, None);
        let id = stage_snippets(&mut st);
        let write = |st: &mut State, t: &str| drop(st.drafts.insert(Field::Snippet, Field::Snippet.with(t)));
        st.field = Some(Field::Snippet);
        write(&mut st, "one\ntwo\n");
        let (out, inner) = seen(&gfx, &st, id);
        let two = inner.caret.unwrap();
        assert!(two.x < 2.0 && two.y > 30.0, "on the empty third line: {two:?}");
        let short = out.body.unwrap();
        assert_eq!(short.0.h, short.1, "nothing to scroll");
        write(&mut st, &"line\n".repeat(60));
        let (out, inner) = seen(&gfx, &st, id);
        let (r, h) = out.body.unwrap();
        assert!(h > r.h * 2.0 && inner.caret.unwrap().bottom() <= h + 0.5, "{h} {:?}", inner.caret);
        assert_eq!(inner.spots[0].r.h, h, "a click anywhere is a click in the text");
    }
    #[test]
    fn what_is_clicked_is_where_the_caret_goes() {
        let (gfx, _queue) = studio();
        let (sh, t) = (&gfx.shared, "First line, long enough to be broken in two\n\nłódź 😀 end");
        for at in 0..=t.chars().count() {
            let r = sh.caret_in(t, TEXT, 400, Some(150.0), at);
            let got = sh.char_in(t, TEXT, 400, Some(150.0), (r.x + 0.2, r.cy()));
            // At a break of the line both of its sides are the same place in the text.
            assert!(got.abs_diff(at) <= 1, "{at}: {got} {r:?}");
        }
        let marks = sh.marks_in(t, TEXT, 400, Some(150.0), (0, t.chars().count()));
        assert!(marks.len() >= 4 && marks.iter().all(|m| m.w > 0.0 && m.right() <= 160.0), "{marks:?}");
        assert!(sh.marks_in(t, TEXT, 400, Some(150.0), (6, 10)).len() == 1);
    }
    #[test]
    fn it_fits_in_every_language() {
        let (gfx, _queue) = studio_abroad();
        for l in i18n::locales() {
            i18n::set_language(l.code);
            let st = demo(true, None, None);
            gfx.shared.cut();
            for id in [0, 1] {
                seen(&gfx, &st, id);
            }
            assert_eq!(gfx.shared.cut(), Vec::<String>::new(), "{}", l.code);
        }
    }
}
