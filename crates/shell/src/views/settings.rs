//! Settings. Each page is a list of rows; every change applies at once.
use super::bar::{limit, utc};
use super::welcome::mark;
use crate::state::*;
use crate::ui::*;
use smooth_core::cities;
use smooth_core::color::{rgb, Color};
use smooth_core::config::*;
use smooth_core::date::minutes;
use smooth_core::i18n::{plural, tr};
use smooth_core::profiles::{Days, Profile, When};
use smooth_core::release::Version;
use smooth_core::usage::seats;
use smooth_core::{rect, Rect};

pub const W: f32 = 880.0;
pub const H: f32 = 620.0;
const NAV: f32 = 216.0;
const ROW_PAD: f32 = 16.0;
const ROW_RADIUS: f32 = 14.0;

pub fn page(p: Page) -> (char, &'static str) {
    match p {
        Page::General => (g::SETTINGS, tr("General")),
        Page::Look => (g::BRUSH, tr("Appearance")),
        Page::Bar => (g::APPS, tr("Bar")),
        Page::Apps => (g::LIST, tr("Apps")),
        Page::Startup => (g::POWER, tr("Startup apps")),
        Page::Debloat => (g::LEAF, tr("Debloat")),
        Page::Spaces => (g::SCREEN, tr("Profiles and layouts")),
        Page::Home => (g::GRID, tr("Home panel")),
        Page::Floating => (g::WINDOW, tr("Floating windows")),
        Page::Clock => (g::CLOCK, tr("Floating clock")),
        Page::Search => (g::SEARCH, tr("Start and search")),
        Page::Alerts => (g::BELL, tr("Notifications")),
        Page::Keys => (g::KEYBOARD, tr("Shortcuts")),
        Page::Ai => (g::BOLT, tr("AI limits")),
        Page::Feeds => (g::GLOBE, tr("Weather and accounts")),
        Page::Privacy => (g::SHIELD, tr("Privacy")),
        Page::About => (g::INFO, tr("About")),
    }
}

/// The words that are looked for.
pub fn words(st: &State) -> Vec<String> {
    smooth_core::search::folded(st.draft(Field::Find)).split([' ', '-']).filter(|w| !w.trim().is_empty()).map(String::from).collect()
}
/// Something is typed into the search.
pub fn searching(st: &State) -> bool {
    !words(st).is_empty()
}
/// Of all these rows, what was looked for.
pub fn found(l: &mut List, all: impl FnOnce(&mut List)) {
    let st = l.ui.st;
    if !l.find(&words(st), all) {
        l.note(&tr("Nothing called “{}”.").replace("{}", st.draft(Field::Find).trim()));
        l.note(tr("Try “icon”, “theme” or “taskbar”."));
    }
}
/// The rows of a page, or what was looked for on any of them.
fn shown(l: &mut List, p: Page) {
    if !searching(l.ui.st) {
        return rows(l, p);
    }
    found(l, |l| {
        for p in Page::ALL {
            l.about(page(p).1, Act::Open(What::Settings(p)));
            rows(l, p);
        }
    });
}
/// The search above the pages.
pub fn search(ui: &mut Ui, r: Rect) {
    ui.field(r, Field::Find, tr("Search"), Some(g::SEARCH), 13.0);
}

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let mut a = ui.p.area();
    let mut nav = a.cut_left(NAV).inset(12.0, 14.0);
    let mut top = nav.cut_top(46.0);
    top.cut_left(8.0);
    mark(ui, top.cut_left(22.0).center(20.0, 20.0));
    top.cut_left(10.0);
    ui.text(smooth_core::APP, top, 15.0, 600, c.text);
    search(ui, nav.cut_top(36.0));
    nav.cut_top(8.0);
    let hunt = searching(ui.st);
    let all: Vec<Page> = Page::ALL.into_iter().filter(|x| x.from() == *x).collect();
    let row = (nav.h / all.len() as f32).min(38.5);
    for x in all {
        let r = nav.cut_top(row).inset(0.0, 1.5);
        let on = x == p.from() && !hunt;
        let (gl, name) = page(x);
        if on {
            ui.out.ring = Some((r, 12.0));
        }
        ui.spot(r, name, 12.0, Act::Open(What::Settings(x))).role = Role::Radio(on);
        let mut q = r.inset(11.0, 0.0);
        ui.p.icon(gl, q.cut_left(18.0), 15.0, if on { c.accent } else { c.dim });
        q.cut_left(11.0);
        ui.text(name, q, 13.0, if on { 600 } else { 400 }, c.text);
        if x == Page::About && ui.st.update.newer().is_some() {
            ui.p.circle(r.right() - 14.0, r.cy(), 3.5, c.accent);
        }
    }
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);
    let mut a = a.inset(26.0, 16.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.text(if hunt { tr("Search") } else { page(p).1 }, head, 20.0, 600, c.text);
    a.cut_top(8.0);
    let h = tall(ui, a.w, |l| shown(l, p));
    ui.out.body = Some((a, h + 12.0));
}

pub fn body(ui: &mut Ui, p: Page) {
    list(ui, |l| shown(l, p));
}

pub struct List<'u, 'a, 'p> {
    pub ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    dry: bool,
    filter: Option<Filter>,
    /// More to find the next row by: what can be chosen there.
    more: String,
}
/// Lets only some of the rows through, and nothing but rows.
struct Filter {
    by: By,
    /// The page they are on, and the part of it.
    page: String,
    part: String,
    /// Where that page is, as long as nobody was told that something on it was found.
    head: Option<Act>,
    /// What there was already. Some things are on two pages.
    seen: Vec<(String, String)>,
}
enum By {
    /// All of these words, wherever they are.
    Words(Vec<String>),
    Titles(Vec<String>),
}
impl Filter {
    fn takes(&mut self, title: &str, sub: &str, more: &str) -> bool {
        let ok = match &self.by {
            By::Titles(t) => t.iter().any(|t| t == title),
            By::Words(w) => {
                let all = [title, sub, more, &smooth_core::i18n::also(title), &self.page, &self.part].join("\n");
                let all = smooth_core::search::folded(&all);
                w.iter().all(|w| told(&all, w))
            }
        };
        let this = (title.to_string(), sub.to_string());
        let new = ok && !self.seen.contains(&this);
        if new {
            self.seen.push(this);
        }
        new
    }
}
/// Whether a text has this word in it. A short one has to begin a word, or "ram" would find every program. Where there are no spaces
/// between words nobody can tell where one begins.
fn told(text: &str, word: &str) -> bool {
    let letters = |c: char| c.is_alphanumeric() && c < '\u{1100}';
    if word.chars().count() > 3 || !word.chars().all(letters) {
        return text.contains(word);
    }
    // In Arabic "the" is a part of the word.
    text.match_indices(word).any(|(i, _)| !text[..i].strip_suffix("ال").unwrap_or(&text[..i]).chars().next_back().is_some_and(letters))
}
/// A list narrower than this puts what does not fit next to the words below them.
const NARROW: f32 = 420.0;
/// The height of a control below its words there.
const UNDER: f32 = 42.0;

/// How tall a list is: it is laid out without painting.
pub fn tall(ui: &mut Ui, w: f32, rows: impl FnOnce(&mut List)) -> f32 {
    let mut l = List { ui, a: rect(0.0, 0.0, w, 1e5), dry: true, filter: None, more: String::new() };
    rows(&mut l);
    1e5 - l.a.h
}
/// Paint one that fills the area.
pub fn list(ui: &mut Ui, rows: impl FnOnce(&mut List)) {
    let a = ui.p.area();
    rows(&mut List { ui, a, dry: false, filter: None, more: String::new() });
}

impl List<'_, '_, '_> {
    pub fn width(&self) -> f32 {
        self.a.w
    }
    /// Room for something of another kind.
    pub fn block(&mut self, h: f32) -> Option<Rect> {
        if self.filter.is_some() {
            return None;
        }
        let r = self.a.cut_top(h);
        (!self.dry).then_some(r)
    }
}

impl List<'_, '_, '_> {
    fn filtered(&mut self, by: By, rows: impl FnOnce(&mut Self)) -> bool {
        self.filter = Some(Filter { by, page: String::new(), part: String::new(), head: None, seen: vec![] });
        rows(self);
        self.filter.take().is_some_and(|f| !f.seen.is_empty())
    }
    /// Of these rows, only the ones with all of the words. Says whether there were any.
    pub fn find(&mut self, words: &[String], rows: impl FnOnce(&mut Self)) -> bool {
        self.filtered(By::Words(words.to_vec()), rows)
    }
    /// Of these rows, only the ones with such a title.
    pub fn only(&mut self, titles: &[&str], rows: impl FnOnce(&mut Self)) {
        self.filtered(By::Titles(titles.iter().map(|t| t.to_string()).collect()), rows);
    }
    /// The rows that follow are on that page, which `leads` opens.
    pub fn about(&mut self, page: &str, leads: Act) {
        if let Some(f) = &mut self.filter {
            (f.page, f.part, f.head) = (page.into(), String::new(), Some(leads));
        }
    }
    /// Above the first row that was found on a page: which one that is, and the way there.
    fn head(&mut self) {
        let Some((page, act)) = self.filter.as_mut().and_then(|f| Some((f.page.clone(), f.head.take()?))) else { return };
        self.a.cut_top(6.0);
        let r = self.a.cut_top(32.0);
        if self.dry {
            return;
        }
        let c = self.ui.c;
        let w = self.ui.p.measure(&page, 12.5, 600).ceil();
        let r = rect(r.x, r.y + 2.0, (w + 36.0).min(r.w), 28.0);
        self.ui.text(&page, rect(r.x + 8.0, r.y, r.w - 30.0, r.h), 12.5, 600, c.dim);
        self.ui.p.icon(g::RIGHT, rect(r.right() - 22.0, r.y, 14.0, r.h), 10.0, c.dim);
        self.ui.spot(r, &page, 9.0, act);
    }
    /// What a control may take of the width of a row.
    fn most(&self, part: f32) -> f32 {
        (self.a.w - 2.0 * ROW_PAD) * if self.a.w < NARROW { 1.0 } else { part }
    }
    /// The page it is on if that matters, the words in as many lines as they need, and the control beside or below them.
    fn narrow(&mut self, title: &str, sub: &str, ctl: f32, under: f32) -> Option<Rect> {
        let sh = self.ui.p.shared();
        let page = self.filter.as_ref().filter(|f| matches!(f.by, By::Words(_))).map(|f| f.page.clone());
        let w = self.a.w - 2.0 * ROW_PAD;
        let long = sh.measure(title, 13.5, 400, None).0.max(page.as_ref().map_or(0.0, |p| sh.measure(p, 11.5, 400, None).0)).ceil();
        let beside = ctl <= 110.0 || long + 14.0 + ctl <= w;
        let w = if beside && ctl > 0.0 { w - ctl - 14.0 } else { w };
        let tall = |t: &str, size| if t.is_empty() { 0.0 } else { sh.measure(t, size, 400, Some(w)).1.ceil() };
        let (first, second, third) = (if page.is_some() { 17.0 } else { 0.0 }, tall(title, 13.5), tall(sub, 12.0));
        let words = first + second + if third > 0.0 { third + 2.0 } else { 0.0 };
        let h = (words + 20.0).max(44.0);
        let r = self.a.cut_top(h + if beside { 0.0 } else { under } + 6.0).inset(0.0, 3.0);
        if self.dry {
            return None;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        let mut q = rect(r.x + ROW_PAD, r.y + (h - words) / 2.0, w, words);
        if let Some(p) = page {
            self.ui.text(&p, q.cut_top(first), 11.5, 400, c.faint);
        }
        self.ui.para(title, q.cut_top(second), 13.5, c.text);
        if third > 0.0 {
            q.cut_top(2.0);
            self.ui.para(sub, q.cut_top(third), 12.0, c.faint);
        }
        Some(if beside { r } else { rect(r.x, r.bottom() - under - 6.0, r.w, under) })
    }
}

type Pick<'x> = (&'x str, bool, Change);

impl List<'_, '_, '_> {
    pub fn section(&mut self, s: &str) {
        if let Some(f) = &mut self.filter {
            f.part = s.into();
            return;
        }
        self.a.cut_top(8.0);
        let r = self.a.cut_top(28.0);
        if !self.dry {
            self.ui.text(s, r.inset(4.0, 0.0), 12.5, 600, self.ui.c.dim);
        }
    }
    /// Inline controls use the padded content area. A switch uses the entire card.
    pub fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        self.card(title, sub, ctl, UNDER).map(|r| r.inset(ROW_PAD, 0.0))
    }
    fn card(&mut self, title: &str, sub: &str, ctl: f32, under: f32) -> Option<Rect> {
        let more = std::mem::take(&mut self.more);
        if self.filter.as_mut().is_some_and(|f| !f.takes(title, sub, &more)) {
            return None;
        }
        if self.a.w < NARROW {
            return self.narrow(title, sub, ctl, under);
        }
        self.head();
        let r = self.a.cut_top(if sub.is_empty() { 50.0 } else { 62.0 }).inset(0.0, 3.0);
        if self.dry {
            return None;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        let q = r.inset(ROW_PAD, 0.0);
        let w = q.w - ctl - 14.0;
        if sub.is_empty() {
            self.ui.text(title, rect(q.x, q.y, w, q.h), 13.5, 400, c.text);
        } else {
            self.ui.text(title, rect(q.x, q.y + 9.0, w, 20.0), 13.5, 400, c.text);
            self.ui.text(sub, rect(q.x, q.y + 29.0, w, 18.0), 12.0, 400, c.faint);
        }
        Some(r)
    }
    /// Something with a picture, or else its first letter, for lists that are not settings. The card, and the part of it for `ctl` of controls: beside the words, or
    /// below them where there is no room.
    pub fn entry(&mut self, icon: Option<&str>, title: &str, sub: &str, ctl: f32) -> Option<(Rect, Rect)> {
        const ICON: f32 = 28.0;
        let narrow = self.a.w < NARROW;
        let w = self.a.w - 2.0 * ROW_PAD - ICON - 12.0 - if narrow { 0.0 } else { ctl + 14.0 };
        let first = if narrow { self.ui.p.shared().measure(title, 13.5, 400, Some(w)).1.ceil().max(20.0) } else { 20.0 };
        let card = self.block(first + 42.0 + if narrow { UNDER } else { 0.0 })?.inset(0.0, 3.0);
        let c = self.ui.c;
        self.ui.p.fill(card, ROW_RADIUS, c.card);
        let (mut q, h) = (card.inset(ROW_PAD, 0.0), first + 36.0);
        let at = rect(q.x, q.y + (h - ICON) / 2.0, ICON, ICON);
        // Out of sight there is no need to load anything.
        match icon.filter(|_| self.ui.p.sees(at)).and_then(|k| self.ui.st.icon(k)) {
            Some(b) => self.ui.p.image_fit(&b, at, 1.0),
            None => letter(self.ui.p, &c, title, at),
        }
        q.cut_left(ICON + 12.0);
        let at = rect(q.x, q.y + 9.0, w, first);
        if narrow {
            self.ui.para(title, at, 13.5, c.text);
        } else {
            self.ui.text(title, at, 13.5, 400, c.text);
        }
        self.ui.text(sub, rect(q.x, at.bottom(), w, 18.0), 12.0, 400, c.faint);
        let strip = if narrow { rect(card.x, card.y + h - 2.0, card.w, UNDER) } else { card };
        Some((card, strip.inset(ROW_PAD, 0.0)))
    }
    /// Something that needs more than a line: a title, and paragraphs below it. `mark`: a line with a sign of its own. `more`: one that matters now.
    /// The card, and the part of it for `ctl` of controls.
    pub fn explained(&mut self, title: &str, lines: &[&str], mark: Option<(char, &str)>, more: &str, ctl: f32) -> Option<(Rect, Rect)> {
        let sh = self.ui.p.shared();
        let all = self.a.w - 2.0 * ROW_PAD;
        // A button that takes half of the card goes below the words.
        let under = ctl > 60.0 && self.a.w < NARROW;
        let w = if under || ctl <= 0.0 { all } else { all - ctl - 14.0 };
        let tall = |t: &str, size, weight, w| if t.is_empty() { 0.0 } else { sh.measure(t, size, weight, Some(w)).1.ceil() };
        let first = tall(title, 13.5, 400, w);
        let each: Vec<f32> = lines.iter().map(|t| tall(t, 12.0, 400, w)).collect();
        let (signed, last) = (mark.map_or(0.0, |m| tall(m.1, 12.0, 400, w - 18.0)), tall(more, 12.0, 400, w));
        let words = first + each.iter().chain([&signed, &last]).filter(|h| **h > 0.0).map(|h| h + 3.0).sum::<f32>();
        let card = self.block(words + 26.0 + if under { UNDER } else { 0.0 })?.inset(0.0, 3.0);
        let c = self.ui.c;
        self.ui.p.fill(card, ROW_RADIUS, c.card);
        let mut q = rect(card.x + ROW_PAD, card.y + 10.0, w, words);
        self.ui.para(title, q.cut_top(first), 13.5, c.text);
        for (t, h) in lines.iter().zip(each) {
            q.cut_top(3.0);
            self.ui.para(t, q.cut_top(h), 12.0, c.dim);
        }
        if let Some((glyph, t)) = mark {
            q.cut_top(3.0);
            let mut r = q.cut_top(signed);
            self.ui.p.icon(glyph, r.cut_left(18.0).cut_top(16.0).center(14.0, 14.0), 12.0, c.accent);
            self.ui.para(t, r, 12.0, c.dim);
        }
        if last > 0.0 {
            q.cut_top(3.0);
            self.ui.para(more, q.cut_top(last), 12.0, c.text);
        }
        let strip = if under { rect(card.x, card.bottom() - UNDER - 2.0, card.w, UNDER) } else { card };
        Some((card, strip.inset(ROW_PAD, 0.0)))
    }
    /// Whether only what somebody looks for is shown.
    pub fn searches(&self) -> bool {
        self.filter.is_some()
    }
    pub fn toggle(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        self.switch(title, sub, on, Act::Set(Change::new(f)));
    }
    pub fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.card(title, sub, 44.0, UNDER) {
            self.ui.toggle(r, ROW_PAD, ROW_RADIUS, on, title, act);
        }
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        self.choose(title, sub, &items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect::<Vec<_>>());
    }
    fn choose(&mut self, title: &str, sub: &str, items: &[(String, bool, Act)]) {
        let w = items.iter().map(|i| self.ui.p.measure(&i.0, 12.5, 600)).fold(0.0, f32::max) + 26.0;
        let w = (w * items.len() as f32).min(self.most(0.62));
        // Where not all of them fit next to each other, they take more lines.
        let fits = |n: usize| items.chunks(n).all(|c| c.iter().map(|i| self.ui.segment(&i.0) + 3.0).sum::<f32>() + 3.0 <= w);
        let n = if self.a.w < NARROW { (1..=items.len()).rev().find(|n| fits(*n)).unwrap_or(1) } else { items.len().max(1) };
        let lines = items.len().div_ceil(n) as f32;
        self.offers(items.iter().map(|i| i.0.as_str()));
        let Some(q) = self.card(title, sub, w, UNDER + (lines - 1.0) * 36.0).map(|r| r.inset(ROW_PAD, 0.0)) else { return };
        let from = self.ui.out.spots.len();
        let mut r = rect(q.right() - w, q.cy() - 17.0 - (lines - 1.0) * 18.0, w, 34.0);
        for c in items.chunks(n) {
            self.ui.segments(r, c);
            r.y += 36.0;
        }
        // Whoever cannot see the row hears which one it is.
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    /// Something between two ends, `v` of the way, and how much that is.
    fn slider(&mut self, title: &str, sub: &str, v: f32, says: &str, slide: Slide) {
        let Some(q) = self.row(title, sub, 250.0) else { return };
        self.ui.slider(rect(q.right() - 198.0, q.cy() - 14.0, 132.0, 28.0), v, None, title, slide);
        let color = self.ui.c.text;
        self.ui.right(says, rect(q.right() - 58.0, q.y, 58.0, q.h), 12.5, 400, color);
    }
    /// The next row can also be found by these.
    fn offers<'x>(&mut self, all: impl Iterator<Item = &'x str>) {
        if self.filter.is_some() {
            self.more = all.collect::<Vec<_>>().join("\n");
        }
    }
    /// A choice among many, which opens as a menu under the pointer.
    fn select(&mut self, title: &str, sub: &str, label: &str, widest: f32, menu: Menu) {
        let w = (widest + 52.0).min(self.most(0.5));
        let Some(q) = self.row(title, sub, w) else { return };
        let r = rect(q.right() - w, q.cy() - 16.0, w, 32.0);
        self.ui.p.icon(g::DOWN, rect(r.right() - 30.0, r.y, 20.0, r.h), 12.0, self.ui.c.dim);
        self.ui.button(r.inset(0.0, 0.0), None, label, Kind::Normal, Act::Open(What::Menu(menu))).detail = title.into();
    }
    pub fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        self.buttons(title, sub, &[(label, Kind::Normal, act)]);
    }
    pub fn buttons(&mut self, title: &str, sub: &str, all: &[(&str, Kind, Act)]) {
        const GAP: f32 = 8.0;
        let wide = |l: &str| self.ui.p.measure(l, 13.0, 600) + 32.0;
        let widths: Vec<f32> = all.iter().map(|b| wide(b.0)).collect();
        self.offers(all.iter().map(|b| b.0));
        let Some(mut q) = self.row(title, sub, widths.iter().map(|w| w + GAP).sum::<f32>() - GAP) else { return };
        let detail = [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        for ((label, kind, act), w) in all.iter().zip(widths).rev() {
            let r = q.cut_right(w);
            self.ui.button(rect(r.x, r.cy() - 16.0, w, 32.0), None, label, *kind, act.clone()).detail.clone_from(&detail);
            q.cut_right(GAP);
        }
    }
    fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        let w = self.most(0.36);
        if let Some(q) = self.row(title, sub, w) {
            self.ui.field(rect(q.right() - w, q.cy() - 17.0, w, 34.0), f, hint, None, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }
    pub fn note(&mut self, s: &str) {
        if self.filter.is_some() {
            return;
        }
        let w = self.a.w - 8.0;
        let h = self.ui.p.shared().measure(s, 12.5, 400, Some(w)).1;
        let r = self.a.cut_top(h + 12.0);
        if !self.dry {
            self.ui.para(s, rect(r.x + 4.0, r.y + 4.0, w, h), 12.5, self.ui.c.dim);
        }
    }
}

macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Change::new(|c: &mut Config| c.$a.$b = $val))),+]
    };
}

/// Who finds the files now, and why it is not Everything although that is there. Nothing until it is known.
fn finder(st: &State) -> (String, &'static str) {
    use smooth_core::files::{Finder, Why};
    match &st.finder {
        None => Default::default(),
        Some(Finder::Everything(v)) => (format!("Everything {v}").trim_end().into(), ""),
        Some(Finder::Windows(why)) => {
            let why = match why {
                None => "",
                Some(Why::Loading) => tr("Everything is still reading the disks"),
                Some(Why::Silent) => tr("Everything did not answer"),
            };
            (tr("Windows Search").into(), why)
        }
    }
}

pub fn island_name(i: Island) -> &'static str {
    match i {
        Island::Status => tr("Clock and status"),
        Island::Tray => tr("Tray icons"),
        Island::Pill => tr("Pill"),
        Island::Apps => tr("Apps"),
        Island::Memory => tr("Memory"),
        Island::Cpu => tr("Processor"),
        Island::Gpu => tr("Graphics card"),
        Island::Disk => tr("Disks"),
        Island::Network => tr("Network"),
        Island::Ai => tr("AI limits"),
        Island::Github => "GitHub",
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
        Island::ShowDesktop => tr("Show desktop"),
        Island::Search => tr("Search"),
        Island::Buttons => tr("Your own buttons"),
        Island::Desktops => tr("Virtual desktops"),
        Island::Profile => tr("Bar profiles"),
    }
}

/// The ways to share the room on the bar.
pub fn shares(now: Share) -> [(&'static str, bool, Change); 4] {
    [(tr("Centered"), Share::Middle), (tr("Balanced"), Share::Balanced), (tr("Even"), Share::Even), (tr("By hand"), Share::Free)]
        .map(|(l, s)| (l, s == now, Change::new(move |c: &mut Config| c.bar.share_room(s))))
}
pub fn share_says(s: Share) -> &'static str {
    match s {
        Share::Middle => tr("The middle stays in the middle of the screen"),
        Share::Balanced => tr("As much space on both sides of the middle"),
        Share::Even => tr("The same space between all of them"),
        Share::Free => tr("Everything stays where you put it"),
    }
}

fn profile(id: u32, f: impl Fn(&mut Profile) + 'static) -> Change {
    Change::new(move |c: &mut Config| c.profiles.get_mut(id).into_iter().for_each(&f))
}
pub fn use_profile(id: u32) -> Act {
    Act::Set(Change::new(move |c: &mut Config| c.profiles.choose(id, &mut c.bar)))
}
/// Names people may have thought of, as long as there are any.
pub fn new_profile(st: &State) -> Act {
    let list = &st.cfg.profiles.list;
    let free = [tr("Work"), tr("Gaming"), tr("At home")].into_iter().find(|n| !list.iter().any(|p| p.name == *n));
    let name = free.unwrap_or_default();
    Act::Set(Change::new(move |c: &mut Config| {
        c.profiles.add(&c.bar, tr("Everyday"), name);
    }))
}
/// The cities that may be meant and are not on the clock yet, with their countries: from the list, or else the towns that were found for it.
pub fn cities(st: &State) -> Vec<(cities::City, String)> {
    let q = st.draft(Field::City).trim();
    let mut all: Vec<_> = cities::find(q).into_iter().map(|(c, country)| (c, country.to_string())).collect();
    if all.is_empty() && st.towns_for == q {
        all = st.towns.iter().filter(|t| !t.zone.is_empty()).map(|t| (cities::City { name: t.name.clone(), zone: t.zone.clone() }, t.region.clone())).collect();
    }
    all.retain(|x| !st.cfg.clock.cities.contains(&x.0));
    all
}
fn profiles(l: &mut List) {
    let st = l.ui.st;
    let all = &st.cfg.profiles;
    l.section(tr("Bar profiles"));
    if all.list.is_empty() {
        l.note(tr("A profile is a bar of its own, with its own apps, parts and place. Make one for work and one for games, and change between them with a click."));
    }
    l.button(tr("New profile"), tr("Starts as the bar is now. What you change on the bar from then on belongs to it"), tr("Add"), new_profile(st));
    for p in &all.list {
        let (id, on, name) = (p.id, all.now == Some(p.id), st.profile_name(p.id));
        l.section(&name);
        let remove = Act::Set(Change::new(move |c: &mut Config| c.profiles.remove(id, &mut c.bar)));
        let mut both = vec![(tr("Use"), Kind::Primary, use_profile(id)), (tr("Remove"), Kind::Normal, remove)];
        if on {
            both.remove(0);
        }
        l.buttons(if on { tr("In use") } else { tr("Not in use") }, "", &both);
        l.field(tr("Name"), "", Field::Profile(id), &name);
        l.pick(
            tr("Comes by itself"),
            tr("And leaves again when that is over"),
            &[(When::Never, tr("Never")), (When::Time, tr("At a time")), (When::App, tr("With an app"))].map(|(w, t)| (t, p.when == w, profile(id, move |p| p.when = w))),
        );
        match p.when {
            When::Never => {}
            When::Time => {
                l.pick(
                    tr("Days"),
                    "",
                    &[(Days::Every, tr("Every day")), (Days::Work, tr("Monday to Friday")), (Days::Weekend, tr("Weekends"))].map(|(d, t)| (t, p.days == d, profile(id, move |p| p.days = d))),
                );
                l.field(tr("From and until"), "", Field::Hours(id), "9:00 – 17:00");
            }
            When::App => {
                let label = if p.app.is_empty() { tr("Choose").to_string() } else { st.app_name(&p.app) };
                let wide = l.ui.p.measure(&label, 13.0, 600).min(180.0);
                l.select(tr("While this app is open"), "", &label, wide, Menu::ProfileApp(id));
            }
        }
    }
}
fn buttons(l: &mut List) {
    use smooth_core::buttons::{Does, MOST};
    let st = l.ui.st;
    let all = &st.cfg.bar.buttons;
    l.section(tr("Your own buttons"));
    if all.len() < MOST {
        l.button(tr("New button"), tr("For an app, a folder, a website or a command, one click away on the bar"), tr("Add"), Act::Button(0));
    }
    for b in all {
        let id = b.id;
        l.section(&st.button_name(b));
        let remove = Act::Set(Change::new(move |c: &mut Config| c.bar.remove_button(id)));
        let is = match b.does {
            _ if b.target.is_empty() => tr("Not filled in yet"),
            Does::App => tr("App"),
            Does::Link => tr("Address"),
            Does::Path => tr("File or folder"),
            Does::Command => tr("Command"),
        };
        l.buttons(is, "", &[(tr("Remove"), Kind::Normal, remove)]);
        l.field(tr("Opens"), tr("The name of an app, a path, an address, or a command"), Field::ButtonDoes(id), "example.com");
        l.field(tr("Name"), "", Field::ButtonName(id), &st.button_name(b));
    }
}
fn layouts(l: &mut List) {
    let st = l.ui.st;
    l.section(tr("Window layouts"));
    l.button(tr("Save the open windows"), tr("Which apps are open, and where. One click brings them back"), tr("Save"), Act::SaveLayout(None));
    for x in &st.cfg.windows.layouts {
        let id = x.id;
        l.section(&x.name);
        let mut apps: Vec<String> = vec![];
        for p in &x.places {
            let n = st.app_name(&p.app);
            if !apps.contains(&n) {
                apps.push(n);
            }
        }
        let remove = Act::Set(Change::new(move |c: &mut Config| c.windows.layouts.retain(|l| l.id != id)));
        l.buttons(&apps.join(", "), "", &[(tr("Bring back"), Kind::Primary, Act::BringLayout(id)), (tr("Save again"), Kind::Normal, Act::SaveLayout(Some(id))), (tr("Remove"), Kind::Normal, remove)]);
        l.field(tr("Name"), "", Field::Layout(id), "");
    }
}

pub fn rows(l: &mut List, p: Page) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    match p {
        Page::General => {
            l.section(tr("Basics"));
            let all = smooth_core::i18n::locales();
            let label = smooth_core::i18n::find(&cfg.general.language).map_or(tr("Auto"), |l| l.name());
            let widest = all.iter().map(|l| l.name()).chain([tr("Auto")]).map(|n| l.ui.p.measure(n, 13.0, 600)).fold(0.0, f32::max);
            l.offers(all.iter().map(|l| l.name()));
            l.select(tr("Language"), "", label, widest, Menu::Language);
            l.field(tr("What to call you"), "", Field::Name, st.user.split(' ').next().unwrap_or(""));
            l.pick(tr("Size"), "", picks!(cfg.general.size, general.size; tr("Small") => Size::Small, tr("Normal") => Size::Normal, tr("Large") => Size::Large, tr("Larger") => Size::Larger));
            l.pick(tr("Clock"), "", picks!(cfg.general.clock, general.clock; tr("Automatic") => Clock::Auto, tr("24 h") => Clock::H24, tr("12 h") => Clock::H12));
            l.toggle(tr("Week starts on Monday"), "", cfg.general.week_starts_monday, |c| c.general.week_starts_monday ^= true);
            l.section("Windows");
            l.switch(tr("Start with Windows"), "", st.autostart, Act::Autostart(!st.autostart));
            l.toggle(tr("Replace the taskbar"), tr("The Windows taskbar hides while this runs"), cfg.general.replace_taskbar, |c| c.general.replace_taskbar ^= true);
            l.toggle(tr("Step aside for games"), tr("Hides the bar in full-screen games. Win and Alt+Tab follow your shortcut settings"), cfg.games.step_aside, |c| c.games.step_aside ^= true);
            if cfg.games.step_aside {
                l.section(tr("Programs treated as games"));
                for e in &cfg.games.exes {
                    let gone = e.clone();
                    let sub = if e.contains('\\') { e.as_str() } else { "" };
                    l.button(&smooth_platform::util::file_stem(e), sub, tr("Remove"), Act::Set(Change::new(move |c| c.games.exes.retain(|x| *x != gone))));
                }
                l.field(tr("Add by its name"), tr("For games Smooth does not know by itself"), Field::Game, "game.exe");
                l.button(tr("Add a program"), "", tr("Choose a file"), Act::Deed(Deed::AddGame));
            }
        }
        Page::Look => {
            l.section(tr("Glass"));
            l.pick(tr("Theme"), "", picks!(cfg.look.theme, look.theme; tr("Dark") => Theme::Dark, tr("Light") => Theme::Light, tr("Like Windows") => Theme::Auto));
            l.pick(
                tr("Background"),
                tr("Live blurs what is behind; wallpaper costs less"),
                picks!(cfg.look.glass, look.glass; tr("Live") => Glass::Live, tr("Wallpaper") => Glass::Wallpaper, tr("Solid") => Glass::Solid),
            );
            if let Some(q) = l.row(tr("Tint"), tr("How strongly the glass is coloured"), 230.0) {
                let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
                l.ui.slider(r, (cfg.look.tint - 0.3) / 0.65, None, tr("Tint"), Slide::Tint);
            }
            accent(l);
            l.field(tr("Typeface"), tr("Name of an installed font; empty for the system one"), Field::Font, "Segoe UI");
            l.section(tr("Motion"));
            l.pick(tr("Character"), "", picks!(cfg.look.style, look.style; tr("Springy") => MotionStyle::Springy, tr("Calm") => MotionStyle::Calm));
            l.pick(tr("Speed"), "", picks!(cfg.look.speed, look.speed; tr("Relaxed") => MotionSpeed::Relaxed, tr("Normal") => MotionSpeed::Normal, tr("Snappy") => MotionSpeed::Snappy));
            l.toggle(tr("Scroll long titles"), "", cfg.look.marquee, |c| c.look.marquee ^= true);
            l.toggle(tr("Colour from the album cover"), "", cfg.look.album_colour, |c| c.look.album_colour ^= true);
            if !st.look.animations {
                l.note(tr("Animation effects are switched off in Windows, so everything appears at once here too."));
            }
        }
        Page::Bar => {
            l.section(tr("Position"));
            l.pick(tr("Place on the screen"), "", picks!(cfg.bar.edge, bar.edge; tr("Bottom") => Edge::Bottom, tr("Top") => Edge::Top, tr("Left") => Edge::Left, tr("Right") => Edge::Right));
            l.toggle(tr("On every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true);
            if cfg.bar.all_screens {
                l.pick(
                    tr("Open apps"),
                    tr("On the bar of each screen"),
                    picks!(cfg.bar.apps_on, bar.apps_on; tr("All") => AppsOn::Everywhere, tr("All on main") => AppsOn::MainAndOwn, tr("Only its own") => AppsOn::Own),
                );
            }
            if !cfg.bar.edge.upright() {
                l.toggle(tr("Floating panels"), tr("Open panels without moving the icons on the bar"), cfg.bar.floating_panels, |c| c.bar.floating_panels ^= true);
            }
            l.pick(
                tr("Hide by itself"),
                tr("Touch the screen edge to bring it back"),
                picks!(cfg.bar.hide, bar.hide; tr("Never") => Hide::Never, tr("When in the way") => Hide::Covered, tr("Always") => Hide::Always),
            );
            match cfg.bar.hide {
                Hide::Never => l.toggle(tr("Keep space for the bar"), tr("Maximised windows leave it free"), cfg.bar.reserve_space, |c| c.bar.reserve_space ^= true),
                Hide::Covered => l.note(tr("The bar leaves while a window reaches it. The pill still comes out for notifications, codes and the volume.")),
                Hide::Always => l.note(tr("The pill still comes out for notifications, codes and the volume.")),
            }
            l.section(tr("Islands"));
            l.button(tr("Arrange the islands"), tr("Hold one until they all shake, then drag it along the bar"), tr("Customize"), Act::Open(What::Customize));
            l.pick(tr("Space between the islands"), share_says(cfg.bar.share), &shares(cfg.bar.share));
            if cfg.bar.share != Share::Even {
                l.slider(tr("Distance"), "", (cfg.bar.gap - Bar::GAP_MIN) / (Bar::GAP_MAX - Bar::GAP_MIN), &format!("{} px", cfg.bar.gap as u32), Slide::Gap);
            }
            l.button(tr("Tray icons"), "", tr("Choose"), Act::Open(What::Quick(Quick::Tray)));
            for i in Island::ALL.iter().copied().filter(|i| !i.fixed() && *i != Island::Tray) {
                let on = cfg.bar.order.contains(&i);
                l.switch(island_name(i), "", on, Act::Set(Change::new(move |c| c.bar.show(i, !on))));
            }
            if cfg.bar.order.contains(&Island::Search) && !cfg.bar.edge.upright() {
                l.pick(tr("Search on the bar"), "", picks!(cfg.bar.search, bar.search; tr("Box") => SearchShows::Box, tr("Only the icon") => SearchShows::Icon));
            }
            if cfg.bar.order.contains(&Island::Disk) {
                l.pick(tr("On the disk island"), "", picks!(cfg.bar.disk, bar.disk; tr("Free space") => DiskShows::Free, tr("Activity") => DiskShows::Activity));
            }
        }
        Page::Apps => {
            l.section(tr("Apps on the bar"));
            l.toggle(tr("Middle-click to close an app"), tr("Closes all its windows instead of opening a new one"), cfg.bar.middle_click_closes, |c| c.bar.middle_click_closes ^= true);
            let size = cfg.bar.icon_size;
            l.slider(tr("App icon size"), "", (size - Bar::ICON_SIZE_MIN) / (Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN), &format!("{} px", size as u32), Slide::IconSize);
            l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
            l.toggle(tr("Show names while pointing"), "", cfg.bar.labels, |c| c.bar.labels ^= true);
            for f in &cfg.bar.folders {
                let id = f.id;
                let apps = f.apps.iter().map(|a| st.app_name(a)).collect::<Vec<_>>().join(", ");
                l.button(&st.app_name(&f.key()), &apps, tr("Take all apps out"), Act::Set(Change::new(move |c| c.bar.folders.retain(|f| f.id != id))));
            }
            if cfg.bar.folders.is_empty() {
                l.note(tr("Hold an app on the bar until everything shakes, then drop it on another one to make a folder."));
            }
            for id in &cfg.bar.hidden_apps {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Hidden from the bar"), tr("Show again"), Act::Set(Change::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
            }
            buttons(l);
        }
        Page::Startup => super::startup::rows(l),
        Page::Debloat => super::debloat::rows(l),
        Page::Spaces => {
            profiles(l);
            layouts(l);
        }
        Page::Home => {
            l.section(tr("What the pill opens"));
            l.toggle(tr("Music"), "", cfg.home.media, |c| c.home.media ^= true);
            l.toggle(tr("Timer and focus"), "", cfg.home.timer, |c| c.home.timer ^= true);
            l.toggle(tr("Stash"), tr("Remembers what you copied"), cfg.home.stash, |c| c.home.stash ^= true);
            l.toggle(tr("To do"), "", cfg.home.todo, |c| c.home.todo ^= true);
            l.toggle(tr("Notifications"), "", cfg.home.notifications, |c| c.home.notifications ^= true);
            l.toggle(tr("Calendar"), "", cfg.home.calendar, |c| c.home.calendar ^= true);
            l.section(tr("Focus"));
            l.pick(tr("Length"), "", picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
        }
        Page::Floating => floating(l),
        Page::Clock => clock(l),
        Page::Search => {
            l.section(tr("Search"));
            l.pick(
                tr("Search the web with"),
                "",
                picks!(cfg.search.engine, search.engine; "Google" => Engine::Google, "DuckDuckGo" => Engine::DuckDuckGo, "Bing" => Engine::Bing, "Brave" => Engine::Brave),
            );
            l.toggle(tr("Find files"), tr("Smooth keeps no index of its own"), cfg.search.files, |c| c.search.files ^= true);
            if cfg.search.files {
                let from = l.ui.out.spots.len();
                l.pick(
                    tr("Find files with"),
                    tr("Automatic: Everything, if it runs"),
                    picks!(cfg.search.finder, search.finder; tr("Automatic") => FindWith::Auto, tr("Windows Search only") => FindWith::Windows),
                );
                let (who, why) = finder(l.ui.st);
                // Whoever cannot see the row below hears it with the choice.
                let heard = [who.as_str(), why].iter().filter(|s| !s.is_empty()).map(|s| format!(", {s}")).collect::<String>();
                l.ui.out.spots[from..].iter_mut().for_each(|s| s.detail.push_str(&heard));
                let w = l.ui.p.measure(&who, 13.0, 400).max(120.0);
                if let Some(mut q) = l.row(tr("In use now"), why, w) {
                    let (at, color) = (q.cut_right(w), l.ui.c.dim);
                    l.ui.right(&who, at, 13.0, 400, color);
                }
            }
            l.section(tr("Start"));
            l.toggle(tr("Show recent files"), "", cfg.search.recent, |c| c.search.recent ^= true);
            l.toggle(tr("Show all apps"), tr("Without them only the pinned ones; search still finds everything"), cfg.search.all_apps, |c| c.search.all_apps ^= true);
            l.section(tr("Good to know"));
            l.note(tr("Type a sum to calculate it, “timer 10” to start a timer, “yt”, “gh”, “wiki” or “maps” and a few words to search there."));
            if cfg.search.files {
                l.note(tr("Everything is a free program by voidtools that knows the names of all files. Smooth uses it while it runs, and never installs it."));
            }
        }
        Page::Alerts => {
            l.section(tr("Notifications"));
            l.toggle(tr("Do not disturb"), tr("New ones wait quietly in the home panel"), cfg.alerts.do_not_disturb, |c| c.alerts.do_not_disturb ^= true);
            l.toggle(tr("Show in the pill"), "", cfg.alerts.in_pill, |c| c.alerts.in_pill ^= true);
            if cfg.alerts.in_pill {
                l.toggle(tr("Hide the banners of Windows"), tr("Calls, alarms and reminders get their buttons in the pill"), cfg.alerts.hide_banners, |c| c.alerts.hide_banners ^= true);
            }
            l.pick(tr("For how long"), "", picks!(cfg.alerts.seconds, alerts.seconds; tr("4 s") => 4, tr("6 s") => 6, tr("10 s") => 10, tr("20 s") => 20));
            l.toggle(tr("Offer login codes"), tr("A code from a message is one click from the clipboard"), cfg.alerts.codes, |c| c.alerts.codes ^= true);
            l.toggle(tr("Screenshots"), tr("They wait in the pill for a moment, to be dragged where you need them"), cfg.alerts.shots, |c| c.alerts.shots ^= true);
            l.section("T3 Code");
            l.pick(
                tr("Agents"),
                if st.found.t3.is_some() { tr("The pill tells, a click opens the thread") } else { tr("T3 Code is not on this computer") },
                picks!(cfg.alerts.agents, alerts.agents; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
            );
            l.section(tr("Headsets, mice and other devices"));
            l.pick(
                tr("Tell me"),
                tr("Bluetooth devices that report it to Windows"),
                picks!(cfg.alerts.devices, alerts.devices; tr("Low battery") => Devices::Low, tr("Also connected or gone") => Devices::All, tr("Off") => Devices::Off),
            );
            if st.notes_denied || !cfg.alerts.muted.is_empty() {
                l.section(tr("From other programs"));
            }
            for id in &cfg.alerts.muted {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Muted"), tr("Unmute"), Act::Set(Change::new(move |c| c.alerts.muted.retain(|x| *x != k))));
            }
            if st.notes_denied {
                l.button(tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"), tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()));
            }
        }
        Page::Keys => {
            l.section(tr("Taken over from Windows"));
            l.toggle(tr("Windows key"), tr("Start, Win+1–9, Win+A, Win+N, Win+B, Win+S"), cfg.general.win_key, |c| c.general.win_key ^= true);
            l.toggle("Alt+Tab", tr("Live window switcher; type to filter, Del closes"), cfg.general.alt_tab, |c| c.general.alt_tab ^= true);
            l.toggle(tr("Volume keys"), tr("The pill shows the volume instead of the Windows bubble"), cfg.general.media_keys, |c| c.general.media_keys ^= true);
            l.toggle(
                "Win+V",
                if cfg.feeds.clipboard { tr("What you copied, with pictures and a search") } else { tr("Needs “Remember what I copy”, under Privacy") },
                cfg.general.clips_key,
                |c| c.general.clips_key ^= true,
            );
            l.section(tr("All shortcuts"));
            for (k, t) in [
                ("Win", tr("Start and search")),
                ("Win + 1…9", tr("Open or switch to an app on the bar")),
                ("Win + Shift + 1…9", tr("New window of that app")),
                ("Win + A", tr("Quick settings")),
                ("Win + N", tr("Notifications")),
                ("Win + Shift + N", tr("New note")),
                ("Win + B", tr("Apps in the background")),
                ("Win + V", tr("What you copied")),
                ("Win + Ctrl + V", tr("Sound")),
                ("Alt + Tab", tr("Switch windows")),
                ("Ctrl + ↵", tr("Open a result as administrator")),
                ("Esc", tr("Close")),
            ] {
                if let Some(q) = l.row(t, "", 190.0) {
                    let w = l.ui.p.measure(k, 12.5, 600) + 20.0;
                    let r = rect(q.right() - w, q.cy() - 13.0, w, 26.0);
                    l.ui.p.fill(r, 8.0, l.ui.c.track);
                    l.ui.center(k, r, 12.5, 600, l.ui.c.dim);
                }
            }
            l.note(tr("While a window that runs as administrator is in front, Windows keeps these keys to itself."));
        }
        Page::Ai => {
            l.section(tr("Where the numbers come from"));
            match st.found.t3 {
                Some(n) => {
                    let sub = format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits"));
                    l.toggle("T3 Code", &sub, cfg.ai.t3, |c| c.ai.t3 ^= true)
                }
                None => {
                    l.row("T3 Code", tr("Not on this PC. It knows the limits of all accounts you use in it"), 0.0);
                }
            }
            let (now, sub) = match (cfg.ai.claude, st.claude_ready, st.found.claude) {
                (true, true, _) => (Claude::Code, tr("Connected: limits update while you use it")),
                (true, _, true) => (Claude::App, tr("Claude Code also tells when limits start over")),
                (false, _, true) => (Claude::Off, tr("Nothing is read")),
                _ => (Claude::Off, tr("Reads your limits from Claude Code, never your account")),
            };
            let mut ways = vec![(tr("Off"), Claude::Off), (tr("App"), Claude::App), ("Claude Code", Claude::Code)];
            ways.retain(|w| w.1 != Claude::App || st.found.claude);
            l.choose("Claude", sub, &ways.into_iter().map(|(n, c)| (n.to_string(), now == c, Act::Claude(c))).collect::<Vec<_>>());
            l.toggle("Codex", tr("Reads what it writes down on this PC"), cfg.ai.codex, |c| c.ai.codex ^= true);
            for (i, s) in cfg.ai.sources.iter().enumerate() {
                let name = if s.starts_with("https://") { short_url(s) } else { smooth_platform::util::file_stem(s) };
                let sub = match st.found.own.get(i) {
                    Some(0) => tr("No limits in there").to_string(),
                    Some(n) => plural(*n as u64, "account with limits", "accounts with limits"),
                    None => String::new(),
                };
                let gone = s.clone();
                l.button(&name, &sub, tr("Remove"), Act::Set(Change::new(move |c| c.ai.sources.retain(|x| *x != gone))));
            }
            l.field(tr("Something else"), tr("A JSON file or an https:// address"), Field::Limits, "C:\\…\\limits.json");
            l.button(tr("Example of such a file"), tr("Any program or script can write one"), tr("Copy"), Act::Copy(EXAMPLE.into()));
            if !st.accounts.is_empty() {
                l.section(tr("Accounts"));
                for (p, seat) in st.accounts.iter().zip(seats(&cfg.ai, &st.accounts)) {
                    let used = p.main(cfg.ai.number, utc(st)).map_or(String::new(), |w| limit(&cfg.ai, w.used));
                    let sub = if p.maker == p.name { used } else { smooth_core::i18n::listed(&p.maker, &used) };
                    let to = |s: Seat| -> Change {
                        let id = p.id.clone();
                        Change::new(move |c: &mut Config| {
                            c.ai.accounts.insert(id.clone(), s);
                        })
                    };
                    l.pick(&p.name, &sub, &[(tr("On the bar"), Seat::Bar), (tr("In the panel"), Seat::Panel), (tr("Hidden"), Seat::Hidden)].map(|(n, s)| (n, seat == s, to(s))));
                }
            }
            l.section(tr("On the bar"));
            l.pick(
                tr("How much to show"),
                tr("A click always shows everything"),
                picks!(cfg.ai.detail, ai.detail; tr("Only rings") => Detail::Rings, tr("Numbers") => Detail::Numbers, tr("Names too") => Detail::Names),
            );
            l.pick(tr("Numbers and rings show"), "", picks!(cfg.ai.count, ai.count; tr("What is left") => Count::Left, tr("What is used") => Count::Used));
            l.pick(tr("Which limit"), "", picks!(cfg.ai.number, ai.number; tr("The most used") => Number::Fullest, tr("Session") => Number::Session, tr("Week") => Number::Week));
            let on = cfg.bar.order.contains(&Island::Ai);
            l.switch(tr("Show this island"), "", on, Act::Set(Change::new(move |c| c.bar.show(Island::Ai, !on))));
            l.section(tr("Notifications"));
            l.toggle(tr("Tell me about my limits"), tr("When one is nearly used up, and when it is back"), cfg.ai.warn, |c| c.ai.warn ^= true);
        }
        Page::Feeds => {
            l.section(tr("Weather"));
            match &cfg.weather.town {
                Some(t) => l.button(&t.name, &t.region, tr("Remove"), Act::Set(Change::new(|c| c.weather.town = None))),
                None => {
                    l.field(tr("Town"), tr("Weather comes from Open-Meteo once you choose one"), Field::Town, tr("Search for a town"));
                    if st.towns.is_empty() && st.towns_for == st.draft(Field::Town).trim() && !st.towns_for.is_empty() {
                        l.note(tr("Nothing found"));
                    }
                    for t in st.towns.iter().take(6) {
                        l.button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()));
                    }
                }
            }
            l.pick(tr("Units"), "", picks!(cfg.weather.units, weather.units; "°C" => Units::Celsius, "°F" => Units::Fahrenheit));
            l.section(tr("Calendars"));
            for (i, u) in cfg.feeds.calendars.iter().enumerate() {
                l.button(
                    &short_url(u),
                    tr("Refreshes every half hour"),
                    tr("Remove"),
                    Act::Set(Change::new(move |c| {
                        if i < c.feeds.calendars.len() {
                            c.feeds.calendars.remove(i);
                        }
                    })),
                );
            }
            l.field(tr("Add a calendar"), tr("Private .ics address from Google, Outlook or Apple"), Field::Calendar, "https://…");
            l.section(tr("Accounts"));
            l.field("GitHub", tr("Shows public contributions of this user"), Field::Github, tr("User name"));
        }
        Page::Privacy => {
            l.section(tr("What stays here"));
            l.note(tr("There is no account and no tracking. Notes, clipboard and screen time stay on this PC. They are encrypted, and only your Windows account can read them."));
            l.note(tr("Login codes are forgotten when Smooth closes, unless you pin one. Notifications are only read while the home panel, the pill or login codes need them."));
            l.toggle(tr("Remember what I copy"), tr("Passwords from password managers are always skipped"), cfg.feeds.clipboard, |c| c.feeds.clipboard ^= true);
            l.section(tr("What goes online"));
            l.note(tr("GitHub is asked for new versions, unless you switch that off. The rest only if you switch it on: weather (Open-Meteo), calendars at the addresses you add, public contributions from GitHub. Web searches open in your browser."));
        }
        Page::About => {
            l.section(smooth_core::APP);
            let u = &st.update;
            let title = format!("{} {}", tr("Version"), Version::own());
            let last = || u.looked.map_or(String::new(), |t| tr("looked at {}").replace("{}", &st.clock(minutes(t))));
            match (&u.stage, u.newer()) {
                (Stage::Fetching(_) | Stage::Ready, _) => drop(l.row(&title, tr("Fetching the new version"), 0.0)),
                (_, Some(r)) => l.button(&title, &tr("Smooth {} is here").replace("{}", &r.version.to_string()), tr("See what is new"), Act::Open(What::Update)),
                (Stage::Looking, _) => drop(l.row(&title, tr("Looking for a new version…"), 0.0)),
                (Stage::Failed(e), _) => l.button(&title, e, tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) if u.looked.is_some() => l.button(&title, &format!("{} · {}", tr("This is the newest version"), last()), tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) => l.button(&title, "", tr("Look for a new one"), Act::LookForUpdate),
            }
            l.toggle(tr("Look for new versions"), tr("Asks GitHub a few times a day; nothing is installed by itself"), cfg.general.updates, |c| c.general.updates ^= true);
            l.note(tr("Free software under the GPL 3.0 licence. An independent project, not connected with Microsoft."));
            l.button(tr("Quit"), tr("The Windows taskbar comes back at once"), tr("Quit"), Act::Quit);
        }
    }
}

/// Limits from anywhere, in the format of `usage::own`.
const EXAMPLE: &str = r#"{"name": "Budget", "windows": [{"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200}]}"#;

/// Switch the floating clock on or off.
pub fn show_clock(st: &State) -> Act {
    let on = !st.cfg.clock.show;
    Act::Set(Change::new(move |c: &mut Config| c.clock.show = on))
}
/// The same for the floating clipboard.
pub fn show_board(st: &State) -> Act {
    let on = !st.cfg.board.show;
    Act::Set(Change::new(move |c: &mut Config| c.board.show = on))
}
/// And for the sticky notes.
pub fn show_stickies(st: &State) -> Act {
    let on = !st.cfg.stickies.show;
    Act::Set(Change::new(move |c: &mut Config| c.stickies.show = on))
}
/// And for the battery.
pub fn show_battery(st: &State) -> Act {
    let on = !st.cfg.battery.show;
    Act::Set(Change::new(move |c: &mut Config| c.battery.show = on))
}
/// What floats at the moment, by name.
pub fn afloat(st: &State) -> Vec<&'static str> {
    let c = &st.cfg;
    let all = [
        (st.desk.widget, tr("Small widget")),
        (c.clock.show, tr("Floating clock")),
        (c.board.show, tr("Floating clipboard")),
        (c.stickies.show, tr("Sticky notes")),
        (c.battery.show && st.battery.is_some(), tr("Battery")),
    ];
    all.into_iter().filter(|x| x.0).map(|x| x.1).collect()
}
/// Everything that floats, each with a switch, and what else there is to choose about it.
fn floating(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Show on the screen"));
    l.switch(tr("Show the small widget"), tr("Floats above other windows, also while Smooth is stopped"), st.desk.widget, Act::Deed(Deed::Widget(!st.desk.widget)));
    l.switch(tr("Show the floating clock"), tr("Drag it where you want it, and pull its edges to change its size"), cfg.clock.show, show_clock(st));
    l.switch(tr("Show the floating clipboard"), tr("What you copied, always in reach. A click puts it where you were writing"), cfg.board.show, show_board(st));
    l.switch(tr("Show the sticky notes"), tr("Cards to write on that stay on the screen"), cfg.stickies.show, show_stickies(st));
    if st.battery.is_some() {
        l.switch(tr("Show the battery"), tr("How full it is and how long it lasts, always in sight"), cfg.battery.show, show_battery(st));
    }
    l.button(tr("Put them back where they began"), tr("If you cannot find one, or cannot reach it"), tr("Put back"), Act::Deed(Deed::Gather));
    if st.battery.is_some() {
        l.section(tr("Battery"));
        l.toggle(tr("Show how long it lasts"), "", cfg.battery.time, |c| c.battery.time ^= true);
        l.toggle(tr("Also above films and games"), tr("When something fills the whole screen"), cfg.battery.over, |c| c.battery.over ^= true);
        l.toggle(tr("Let clicks through"), tr("What is under it can be used, but the battery stays where it is"), cfg.battery.through, |c| c.battery.through ^= true);
    }
    l.section(tr("Floating clock"));
    l.button(tr("How the clock looks"), tr("Its face, size and colours, other cities, and days to count down"), tr("Open"), Act::Open(What::Settings(Page::Clock)));
    l.section(tr("Sticky notes"));
    l.toggle(tr("New note with Win+Shift+N"), "", cfg.stickies.key, |c| c.stickies.key ^= true);
    l.toggle(tr("Tell me in the morning"), tr("What there is for the day, once"), cfg.stickies.morning, |c| c.stickies.morning ^= true);
    if cfg.stickies.morning {
        let set = |m: u16| Change::new(move |c: &mut Config| c.stickies.at = m);
        let at = [6, 7, 8, 9, 10].map(|h| (st.clock(h * 60), h as u16 * 60));
        l.pick(tr("From"), "", &at.each_ref().map(|(name, m)| (name.as_str(), cfg.stickies.at == *m, set(*m))));
    }
}
/// Typefaces every Windows has, each quite unlike the others. The first one stands for that of everything else.
const FACES: [&str; 5] = ["Segoe UI", "Bahnschrift", "Consolas", "Georgia", "Impact"];
fn clock(l: &mut List) {
    let st = l.ui.st;
    let c = &st.cfg.clock;
    l.button(tr("Floating windows"), tr("The clock is one of them"), tr("Back"), Act::Open(What::Settings(Page::Floating)));
    if let Some(r) = l.block(196.0) {
        super::clock::preview(l.ui, r);
    }
    l.section(tr("Floating clock"));
    l.switch(tr("Show the floating clock"), tr("Drag it where you want it, and pull its edges to change its size"), c.show, show_clock(st));
    l.section(tr("Time"));
    l.pick(tr("Face"), "", picks!(c.face, clock.face; tr("Digital") => Face::Digital, tr("Analog") => Face::Analog));
    match c.face {
        Face::Digital => l.pick(tr("Hours"), "", picks!(c.hours, clock.hours; tr("Automatic") => Clock::Auto, tr("24 h") => Clock::H24, tr("12 h") => Clock::H12)),
        Face::Analog => l.toggle(tr("Numbers on the dial"), "", c.numbers, |c| c.clock.numbers ^= true),
    }
    l.toggle(tr("Show the seconds"), "", c.seconds, |c| c.clock.seconds ^= true);
    l.pick(tr("Show the date"), "", picks!(c.day, clock.day; tr("Off") => Day::Off, tr("Short") => Day::Short, tr("Long") => Day::Long));
    l.section(tr("Other cities"));
    for (i, x) in c.cities.iter().enumerate() {
        l.button(&x.name, "", tr("Remove"), Act::Set(Change::new(move |c: &mut Config| drop((i < c.clock.cities.len()).then(|| c.clock.cities.remove(i))))));
    }
    if c.cities.len() < cities::MOST {
        l.field(tr("Add a city"), tr("Its time stands under the clock. Towns that are not in the list are looked up at Open-Meteo."), Field::City, tr("Search for a town"));
        let all = self::cities(st);
        if all.is_empty() && st.towns_for == st.draft(Field::City).trim() && !st.towns_for.is_empty() {
            l.note(tr("Nothing found"));
        }
        for (x, country) in all.into_iter().take(5) {
            l.button(&x.name.clone(), &country, tr("Add"), Act::City(x));
        }
    }
    l.section(tr("Count down the days"));
    for (i, x) in c.days.iter().enumerate() {
        l.button(
            &x.name,
            &smooth_core::i18n::capital(&smooth_core::i18n::long_date(x.on)),
            tr("Remove"),
            Act::Set(Change::new(move |c: &mut Config| drop((i < c.clock.days.len()).then(|| c.clock.days.remove(i))))),
        );
    }
    if c.days.len() < cities::MOST {
        l.field(tr("Add a day"), tr("Write what it is and when, such as: Holiday 12 March"), Field::Ahead, tr("Holiday 12 March"));
    }
    l.section(tr("Looks"));
    let of = |v: f32, lo: f32, hi: f32| (v - lo) / (hi - lo);
    let percent = |v: f32| format!("{} %", (v * 100.0).round());
    l.slider(tr("Size of the clock"), "", of(c.size, Floating::SIZE_MIN, Floating::SIZE_MAX), &percent(c.size), Slide::ClockSize);
    let faces = FACES.map(|f| {
        let font = if f == FACES[0] { "" } else { f };
        (f, c.font == font, Change::new(move |c: &mut Config| c.clock.font = font.into()))
    });
    l.pick(tr("Typeface of the clock"), "", &faces);
    l.field(tr("Another typeface"), tr("Name of an installed font"), Field::ClockFont, "Segoe UI");
    l.pick(tr("Strokes"), "", picks!(c.weight, clock.weight; tr("Thin") => Weight::Thin, tr("Normal") => Weight::Normal, tr("Bold") => Weight::Bold));
    colours(l, tr("Colour"), &c.color, super::clock::fits(st), |c, v| c.clock.color = v);
    l.field(tr("A colour of your own"), "", Field::ClockColor, "#ff8800");
    l.pick(tr("Behind it"), "", picks!(c.ground, clock.ground; tr("Glass") => Ground::Glass, tr("Solid") => Ground::Solid, tr("Nothing") => Ground::Off));
    if c.ground != Ground::Off {
        colours(l, tr("Colour behind it"), &c.back, super::clock::fits_behind(st), |c, v| c.clock.back = v);
        l.field(tr("A colour of your own behind it"), "", Field::ClockBack, "#1e3a8a");
        if c.face == Face::Digital {
            l.pick(tr("Corners"), "", picks!(c.corners, clock.corners; tr("Square") => Corners::Square, tr("Rounded") => Corners::Rounded, tr("Round") => Corners::Round));
        }
    }
    l.slider(tr("Opacity"), "", of(c.opacity, Floating::OPACITY_MIN, 1.0), &percent(c.opacity), Slide::ClockOpacity);
    l.section(tr("Where it is"));
    let above = |on: bool| Change::new(move |c: &mut Config| c.clock.above = on);
    l.pick(tr("It lies"), "", &[(tr("Above the windows"), c.above, above(true)), (tr("On the desktop"), !c.above, above(false))]);
    l.toggle(tr("Let clicks through"), tr("What is under it can be used, but the clock stays where it is"), c.through, |c| c.clock.through ^= true);
}

const COLOURS: [&str; 8] = ["#7aa2f7", "#a78bfa", "#f472b6", "#fb7185", "#fb923c", "#facc15", "#4ade80", "#2dd4bf"];
/// Circles to choose a colour from: what is written down, what it is called, a letter for those that depend on something, and how it looks.
fn dots(l: &mut List, title: &str, sub: &str, now: &str, all: &[(&str, &str, &str, Color)], put: fn(&mut Config, String)) {
    let Some(q) = l.row(title, sub, 31.0 * all.len() as f32 + 11.0) else { return };
    let c = l.ui.c;
    let step = (q.w / all.len() as f32).min(31.0);
    let far = (step / 2.0 - 3.0).min(10.0);
    for (n, (hex, name, letter, col)) in all.iter().rev().enumerate() {
        let r = rect(q.right() - (n + 1) as f32 * step, q.cy() - 15.0, step, 30.0);
        l.ui.p.circle(r.cx(), r.cy(), far, *col);
        // Black and white can be told from what they lie on.
        l.ui.p.ring(r.cx(), r.cy(), far, 1.0, 1.0, c.line, c.line);
        if !letter.is_empty() {
            l.ui.center(letter, r, 11.0, 600, if col.contrast(rgb(0x101014)) > col.contrast(Color::WHITE) { rgb(0x101014) } else { Color::WHITE });
        }
        if *hex == now {
            l.ui.p.ring(r.cx(), r.cy(), far + 2.6, 1.8, 1.0, c.text, c.text);
        }
        let v = hex.to_string();
        let s = l.ui.spot(r, name, 13.0, Act::Set(Change::new(move |c| put(c, v.clone()))));
        (s.role, s.detail) = (Role::Radio(*hex == now), title.into());
    }
}
/// A colour from a few that go together, the accent, or whatever fits.
fn colours(l: &mut List, title: &str, now: &str, fits: Color, put: fn(&mut Config, String)) {
    let mut all = vec![("", tr("Automatic"), "A", fits), ("accent", tr("Accent"), "", l.ui.c.accent), ("#ffffff", "#ffffff", "", Color::WHITE), ("#101014", "#101014", "", rgb(0x101014))];
    all.extend(COLOURS.iter().filter_map(|h| Some((*h, *h, "", Color::parse(h)?))));
    dots(l, title, "", now, &all, put);
}
fn accent(l: &mut List) {
    let st = l.ui.st;
    let windows = st.look.accent.map_or(st.accent, |c| smooth_core::color::readable(rgb(c)));
    let mut all = vec![("", tr("Automatic"), "A", st.accent), ("windows", tr("As in Windows"), "W", windows)];
    all.extend(COLOURS.iter().filter_map(|h| Some((*h, *h, "", Color::parse(h)?))));
    dots(l, tr("Accent"), tr("Automatic follows the wallpaper"), &st.cfg.look.accent, &all, |c, v| c.look.accent = v);
}

fn short_url(u: &str) -> String {
    let host = u.split("//").nth(1).unwrap_or(u).split('/').next().unwrap_or(u);
    format!("{host}/…")
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::edit::TextBox;
    #[test]
    fn who_finds_the_files_is_told_and_why() {
        use smooth_core::files::{Finder, Why};
        let _english = crate::render::english();
        let mut st = crate::render::demo(true, None, None);
        let mut told = |f| {
            st.finder = f;
            finder(&st)
        };
        assert_eq!(told(None), (String::new(), ""));
        assert_eq!(told(Some(Finder::Everything("1.4.1".into()))), ("Everything 1.4.1".into(), ""));
        assert_eq!(told(Some(Finder::Everything(String::new()))).0, "Everything");
        assert_eq!(told(Some(Finder::Windows(None))), ("Windows Search".into(), ""));
        assert_eq!(told(Some(Finder::Windows(Some(Why::Loading)))), ("Windows Search".into(), "Everything is still reading the disks"));
        assert_eq!(told(Some(Finder::Windows(Some(Why::Silent)))), ("Windows Search".into(), "Everything did not answer"));
    }
    #[test]
    fn a_city_is_found_in_any_language() {
        let mut st = crate::render::demo(true, None, None);
        let names = |st: &State| cities(st).into_iter().map(|c| (c.0.name, c.0.zone, c.1)).collect::<Vec<_>>();
        let town = |name: &str, region: &str, zone: &str| smooth_core::feeds::Town { name: name.into(), region: region.into(), lat: 0.0, lon: 0.0, zone: zone.into() };
        st.drafts.insert(Field::City, TextBox::new("القاهرة"));
        assert!(names(&st).is_empty());
        (st.towns, st.towns_for) = (vec![town("القاهرة", "مصر", "Egypt Standard Time"), town("Nowhere", "", "")], "القاهرة".into());
        assert_eq!(names(&st), [("القاهرة".into(), "Egypt Standard Time".into(), "مصر".into())]);
        st.cfg.clock.cities.push(cities(&st)[0].0.clone());
        assert!(names(&st).is_empty(), "it is there already");
        // What was found belongs to what was looked for.
        st.drafts.insert(Field::City, TextBox::new("القاهر"));
        assert!(names(&st).is_empty());
        st.drafts.insert(Field::City, TextBox::new("tokyo"));
        assert_eq!(names(&st)[0].0, "Tokyo");
    }
}
