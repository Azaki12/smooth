//! Writing a snippet: what it is called, and its text.
use crate::state::*;
use crate::ui::*;
use smooth_core::color::rgb;
use smooth_core::i18n::tr;
use smooth_core::rich::Change;
use smooth_core::{rect, Rect};

const SIZE: (f32, f32) = (620.0, 500.0);
const PAD: f32 = 24.0;
const TEXT: f32 = 14.0;
/// Around the text, inside the place it is written in.
const EDGE: f32 = 12.0;

/// What every Windows has.
pub const FACES: [&str; 12] = ["Calibri", "Arial", "Segoe UI", "Verdana", "Tahoma", "Trebuchet MS", "Times New Roman", "Georgia", "Cambria", "Segoe Script", "Courier New", "Consolas"];
/// Dark enough to be read on paper.
const INKS: [u32; 7] = [0x1a1b1f, 0x7a7f8a, 0xc62828, 0xd9730d, 0x2e7d32, 0x1f5fbf, 0x7b3fb5];

/// The first of a list of typefaces, which is what is meant.
pub fn family(list: &str) -> String {
    list.split(',').next().unwrap_or("").trim().into()
}
/// What the letters can look like.
fn tools(ui: &mut Ui, r: Rect) {
    let (c, l) = (ui.c, ui.st.look_of_snippet());
    let mut r = r;
    let on = |ui: &mut Ui, q: Rect, on: bool, glyph: char, name: &str, act: Change| {
        if on {
            ui.p.fill(q, 8.0, c.raised);
        }
        ui.p.icon(glyph, q, 14.0, if on { c.text } else { c.dim });
        let x = ui.spot(q, name, 8.0, Act::Dress(act));
        (x.role, x.tip) = (Role::Toggle(on), Some(name.into()));
    };
    on(ui, r.cut_left(30.0), l.bold, g::BOLD, tr("Bold"), Change::Bold(!l.bold));
    on(ui, r.cut_left(30.0), l.italic, g::ITALIC, tr("Italic"), Change::Italic(!l.italic));
    on(ui, r.cut_left(30.0), l.under, g::UNDERLINE, tr("Underlined"), Change::Under(!l.under));
    on(ui, r.cut_left(30.0), l.strike, g::STRIKE, tr("Struck through"), Change::Strike(!l.strike));
    r.cut_left(8.0);
    let size = l.size.round();
    let step = |ui: &mut Ui, q: Rect, glyph: char, name: &str, to: f32| {
        ui.p.icon(glyph, q, 11.0, c.dim);
        ui.spot(q, name, 8.0, Act::Dress(Change::Size(to.clamp(6.0, 72.0)))).tip = Some(name.into());
    };
    step(ui, r.cut_left(26.0), g::MINUS, tr("Smaller letters"), size - 1.0);
    ui.center(&size.to_string(), r.cut_left(26.0), 13.0, 600, c.text);
    step(ui, r.cut_left(26.0), g::ADD, tr("Larger letters"), size + 1.0);
    r.cut_left(8.0);
    let q = r.cut_left(136.0).inset(0.0, 1.0);
    let face = family(&l.family);
    ui.p.fill(q, 9.0, c.well);
    ui.text(if face.is_empty() { crate::sheet::FACE } else { &face }, rect(q.x + 10.0, q.y, q.w - 32.0, q.h), 12.5, 400, c.text);
    ui.p.icon(g::DOWN, rect(q.right() - 24.0, q.y, 18.0, q.h), 10.0, c.dim);
    let x = ui.spot(q, tr("Typeface"), 9.0, Act::Open(What::Menu(Menu::Letters)));
    (x.detail, x.tip) = (face, Some(tr("Typeface").into()));
    r.cut_left(8.0);
    for (n, ink) in INKS.into_iter().enumerate() {
        let (q, ink) = (r.cut_left(22.0), rgb(ink));
        let this = l.colour.unwrap_or(crate::sheet::INK) == ink;
        if this {
            ui.p.stroke(q.center(20.0, 20.0), 10.0, 1.5, c.text);
        }
        ui.p.circle(q.cx(), q.cy(), 6.5, ink);
        ui.p.stroke(q.center(13.0, 13.0), 6.5, 1.0, c.line);
        let x = ui.spot(q, tr("Colour"), 11.0, Act::Dress(Change::Colour(ink)));
        (x.role, x.detail, x.tip) = (Role::Radio(this), (n + 1).to_string(), Some(tr("Colour").into()));
    }
    if ui.st.sheet.rich.is_some() {
        let q = r.cut_right(30.0);
        ui.icon_button(q, g::ERASER, tr("Remove the styles"), Act::Undress).tip = Some(tr("Remove the styles").into());
    }
}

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
    tools(ui, a.cut_top(30.0));
    a.cut_top(8.0);
    let on = ui.st.field == Some(Field::Snippet);
    // What has colours of its own was made for white paper.
    let paper = ui.st.sheet.rich.is_some();
    ui.p.fill(
        a,
        14.0,
        if paper {
            crate::sheet::PAPER
        } else if on {
            c.raised
        } else {
            c.well
        },
    );
    let inside = a.inset(EDGE, EDGE - 2.0);
    ui.out.body = Some((inside, lines_tall(ui.p.shared(), ui.st, Field::Snippet, inside.w, TEXT).max(inside.h)));

    let save = tr("Save");
    let w = ui.p.measure(save, 13.0, 600).max(60.0).ceil() + 44.0;
    ui.button(foot.cut_right(w), None, save, Kind::Primary, Act::Submit(Field::Snippet));
    foot.cut_right(12.0);
    // It is not lost when this is closed, but it is not in the snippet either.
    let changed = ui.st.snippet_changed(id);
    if changed {
        let back = tr("Discard");
        let w = ui.p.measure(back, 13.0, 400).ceil() + 32.0;
        ui.button(foot.cut_right(w), None, back, Kind::Quiet, Act::SnippetBack(id));
        foot.cut_right(12.0);
    }
    let cfg = &ui.st.cfg;
    let hint = match (changed, cfg.general.clips_key && cfg.feeds.clipboard) {
        (true, _) => tr("Not saved yet"),
        (_, true) => tr("Win+V finds it by its name."),
        // The list of Windows, which knows nothing about it, belongs to those keys.
        _ => tr("The search finds it by its name."),
    };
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
    fn looks_go_with_what_is_written() {
        use smooth_core::rich::{Look, PICTURE};
        let (gfx, _queue) = studio();
        let mut st = demo(true, None, None);
        let id = crate::render::stage_signature(&mut st);
        st.field = Some(Field::Snippet);
        assert!(!st.snippet_changed(id), "it was only opened");
        let find = |st: &State, s: &str| {
            let t = st.draft(Field::Snippet);
            t[..t.find(s).unwrap()].chars().count()
        };
        let look = |st: &State, s: &str| -> Look { st.sheet.rich.as_ref().unwrap().of(find(st, s), find(st, s) + s.chars().count()) };
        let choose = |st: &mut State, s: &str| {
            let at = find(st, s);
            let t = st.drafts.get_mut(&Field::Snippet).unwrap();
            t.place(at, false);
            t.place(at + s.chars().count(), true);
        };
        // Its picture is in the first line, before the name.
        let (_, inner) = seen(&gfx, &st, id);
        assert!(st.draft(Field::Snippet).starts_with(PICTURE) && inner.caret.is_some());
        let spans = st.spans(Field::Snippet, 500.0);
        let sh = &gfx.shared;
        let all = sh.in_spans(&spans, || sh.pictures_in(st.draft(Field::Snippet), TEXT, 400, Some(500.0)));
        assert!(all.len() == 1 && all[0].0 == 0 && (all[0].1.w - 72.0).abs() < 0.5 && (all[0].1.h - 72.0).abs() < 0.5 && all[0].1.x.abs() < 1.0, "{all:?}");
        // Another name looks like the old one, and nothing else does.
        choose(&mut st, "Nora Lind");
        for c in ["A", "d", "a"] {
            st.drafts.get_mut(&Field::Snippet).unwrap().insert(c);
            st.follow_sheet();
        }
        assert!(look(&st, "Ada").bold && look(&st, "Ada").size == 15.0 && look(&st, "Harbour master").italic && st.snippet_changed(id));
        // One word, and then the next one that is written.
        choose(&mut st, "Harbour Street");
        st.dress_snippet(Change::Under(true));
        assert!(look(&st, "Harbour Street").under && !look(&st, "4321").under);
        let end = find(&st, "4321");
        st.drafts.get_mut(&Field::Snippet).unwrap().place(end, false);
        st.dress_snippet(Change::Bold(true));
        assert!(st.look_of_snippet().bold && !look(&st, "4321").bold);
        for c in ["n", "o", "w", " "] {
            st.drafts.get_mut(&Field::Snippet).unwrap().insert(c);
            st.follow_sheet();
        }
        assert!(look(&st, "now").bold && !look(&st, "4321").bold);
        // Without any of it the letters stay, and the picture goes.
        st.undress_snippet();
        assert!(st.sheet.rich.is_none() && st.draft(Field::Snippet).contains("now 4321") && !st.draft(Field::Snippet).contains(PICTURE));
        seen(&gfx, &st, id);
    }
    #[test]
    fn a_plain_one_takes_looks_and_something_with_looks() {
        let mut st = demo(true, None, None);
        st.begin_snippet(0, None);
        st.lay_in_snippet(crate::render::signature());
        assert!(st.sheet.rich.as_deref() == Some(&crate::render::signature()), "it is just what was copied");
        st.drafts.get_mut(&Field::Snippet).unwrap().select_all();
        st.drafts.get_mut(&Field::Snippet).unwrap().insert("");
        st.follow_sheet();
        assert!(st.sheet.rich.is_none(), "nothing is left of it");
        st.drafts.insert(Field::Snippet, Field::Snippet.with("Regards, "));
        st.lay_in_snippet(crate::render::signature());
        let r = st.sheet.rich.clone().unwrap();
        assert!(r.letters().starts_with("Regards, ") && r.pictures() == 1 && !r.of(0, 7).bold);
        assert_eq!(st.draft(Field::Snippet), r.text());
        // It waits in another window as it is.
        let other = stage_snippets(&mut st);
        st.begin_snippet(other, None);
        assert!(st.sheet.rich.is_none());
        st.begin_snippet(0, None);
        assert!(st.sheet.rich.as_deref() == Some(&*r));
    }
    #[test]
    fn what_was_not_saved_is_still_there() {
        let (gfx, _queue) = studio();
        let mut st = demo(true, None, None);
        let id = stage_snippets(&mut st);
        let write = |st: &mut State, t: &str| drop(st.drafts.insert(Field::Snippet, Field::Snippet.with(t)));
        let back = |st: &State, id| seen(&gfx, st, id).0.spots.iter().any(|s| s.act == Act::SnippetBack(id));
        st.begin_snippet(id, None);
        let saved = st.draft(Field::Snippet).to_string();
        assert!(!saved.is_empty() && !back(&st, id));
        write(&mut st, "ten more lines");
        assert!(back(&st, id));
        // A new one in between, which is not finished either.
        st.begin_snippet(0, None);
        assert_eq!((st.draft(Field::SnippetName), st.draft(Field::Snippet)), ("", ""));
        write(&mut st, "new");
        for _ in 0..2 {
            st.begin_snippet(id, None);
            assert_eq!(st.draft(Field::Snippet), "ten more lines");
            st.begin_snippet(0, None);
            assert_eq!(st.draft(Field::Snippet), "new");
        }
        assert!(!back(&st, 0));
        st.begin_snippet(id, None);
        st.end_snippet(id);
        st.begin_snippet(id, None);
        assert_eq!(st.draft(Field::Snippet), saved, "not wanted any more");
        // One that is gone has nothing to come back to.
        write(&mut st, "x");
        st.stash.remove(id);
        st.begin_snippet(0, None);
        assert_eq!(st.unsaved_snippets.keys().collect::<Vec<_>>(), [&0]);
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
            let mut st = demo(true, None, None);
            let id = stage_snippets(&mut st);
            gfx.shared.cut();
            for id in [0, 1] {
                seen(&gfx, &st, id);
            }
            st.cfg.general.clips_key = false;
            seen(&gfx, &st, 0);
            // With what was written and not saved.
            assert!(st.snippet_changed(id) && seen(&gfx, &st, id).0.spots.iter().any(|s| s.act == Act::SnippetBack(id)));
            assert_eq!(gfx.shared.cut(), Vec::<String>::new(), "{}", l.code);
        }
    }
}
