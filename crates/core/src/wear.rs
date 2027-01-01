//! What a page says about how its letters look and where its lines begin, as tags and styles say it.
use crate::color::{rgb, Color};
use crate::markup::{decls, font, of_tag, Id, Tree};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::LazyLock;

/// How letters look.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub bold: bool,
    pub italic: bool,
    pub under: bool,
    pub strike: bool,
    /// In points.
    pub size: f32,
    /// Names of typefaces, the best one first. Empty: whatever the other program takes.
    pub family: String,
    pub colour: Option<Color>,
    pub back: Option<Color>,
    pub link: bool,
}
impl Default for Look {
    fn default() -> Self {
        Look { bold: false, italic: false, under: false, strike: false, size: 12.0, family: String::new(), colour: None, back: None, link: false }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Edge {
    #[default]
    Left,
    Centre,
    Right,
}
/// Some lines one below the other that begin on the same side and run the same way. `from` and `to` count the signs of the text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Side {
    pub from: usize,
    pub to: usize,
    pub rtl: bool,
    pub edge: Edge,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    Start,
    End,
    Is(Edge),
}
/// What is said about a line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Place {
    pub rtl: Option<bool>,
    at: Option<At>,
}
impl Place {
    /// Cells beside each other are one line here, so only the way they run counts.
    pub fn row(self) -> Place {
        Place { at: None, ..self }
    }
}
#[derive(Clone, Debug, PartialEq)]
enum Size {
    Points(f32),
    Times(f32),
}
#[derive(Clone, Debug, PartialEq)]
enum Says {
    Bold(bool),
    Italic(bool),
    /// Under it, and through it.
    Line(bool, bool),
    Ink(Option<Color>),
    Back(Color),
    Family(String),
    Size(Size),
    Runs(Option<bool>),
    At(At),
}
/// The styles that were read already. Most pieces say the same as many others.
#[derive(Default)]
pub(crate) struct Styles<'a>(HashMap<&'a str, Rc<Vec<Says>>>);

/// `11.0pt`, `14px`, `120%`.
fn size(s: &str) -> Option<Size> {
    let s = s.trim().to_ascii_lowercase();
    let words = [("xx-small", 7.0), ("x-small", 7.5), ("small", 10.0), ("medium", 12.0), ("large", 13.5), ("x-large", 18.0), ("xx-large", 24.0), ("xxx-large", 36.0)];
    if let Some(w) = words.iter().find(|w| w.0 == s) {
        return Some(Size::Points(w.1));
    }
    match s.as_str() {
        "smaller" => return Some(Size::Times(0.83)),
        "larger" => return Some(Size::Times(1.2)),
        _ => {}
    }
    let at = s.find(|c: char| c.is_ascii_alphabetic() || c == '%')?;
    let n: f32 = s[..at].trim().parse().ok().filter(|n: &f32| n.is_finite())?;
    Some(match &s[at..] {
        "pt" => Size::Points(n),
        "px" => Size::Points(n * 0.75),
        "pc" | "rem" => Size::Points(n * 12.0),
        "in" => Size::Points(n * 72.0),
        "cm" => Size::Points(n * 28.35),
        "mm" => Size::Points(n * 2.835),
        "em" => Size::Times(n),
        "%" => Size::Times(n / 100.0),
        _ => return None,
    })
}
/// How long something is, in points.
pub(crate) fn points(s: &str) -> Option<f32> {
    match size(s)? {
        Size::Points(n) => Some(n),
        Size::Times(_) => None,
    }
}
/// A colour as style sheets write it, with how much can be seen through it. `None`: it says nothing.
pub(crate) fn colour(s: &str) -> Option<Color> {
    static NAMED: LazyLock<HashMap<&str, u32>> = LazyLock::new(|| NAMES.split(' ').filter_map(|p| p.split_once('=').and_then(|(n, c)| Some((n, u32::from_str_radix(c, 16).ok()?)))).collect());
    let s = s.trim().to_ascii_lowercase();
    if let Some(h) = s.strip_prefix('#') {
        if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let full = if h.len() < 5 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_string() };
        let a = match full.len() {
            6 => 1.0,
            8 => u8::from_str_radix(&full[6..], 16).ok()? as f32 / 255.0,
            _ => return None,
        };
        return Color::parse(&full[..6]).map(|c| Color { a, ..c });
    }
    if let Some((name, rest)) = s.split_once('(') {
        // `120deg`, `50%`, `.5`: a number, and whether it is a part of a hundred.
        let all: Vec<&str> = rest.trim_end_matches(')').split([',', ' ', '/']).filter(|p| !p.is_empty()).collect();
        let n = |i: usize| -> Option<(f32, bool)> {
            let p = all.get(i)?;
            let n = p.trim_end_matches('%').trim_end_matches("deg").parse::<f32>().ok().filter(|n| n.is_finite())?;
            Some((n, p.ends_with('%')))
        };
        let part = |i: usize, whole: f32| n(i).map(|(n, of)| (if of { n / 100.0 } else { n / whole }).clamp(0.0, 1.0));
        let a = if all.len() > 3 { part(3, 1.0)? } else { 1.0 };
        let c = match name.trim() {
            "rgb" | "rgba" => Color { r: part(0, 255.0)?, g: part(1, 255.0)?, b: part(2, 255.0)?, a },
            "hsl" | "hsla" => Color::from_hsl(n(0)?.0.rem_euclid(360.0), part(1, 100.0)?, part(2, 100.0)?),
            _ => return None,
        };
        return Some(Color { a, ..round(c) });
    }
    NAMED.get(s.as_str()).map(|n| rgb(*n))
}
/// In an attribute it may stand without its `#`.
fn old_colour(s: &str) -> Option<Color> {
    let s = s.trim();
    colour(s).or_else(|| (s.len() == 6).then(|| colour(&format!("#{s}"))).flatten()).map(|c| Color { a: 1.0, ..c })
}
/// The first colour in `background`.
fn back(s: &str) -> Option<Color> {
    let low = s.to_ascii_lowercase();
    let low = low.split("url(").next().unwrap_or("").trim();
    if low.contains("gradient(") {
        return None;
    }
    match ["rgb", "hsl"].iter().filter_map(|k| low.find(k)).min() {
        Some(at) => colour(low[at..].split_inclusive(')').next()?),
        None => low.split_whitespace().find_map(colour),
    }
}
fn bold(low: &str) -> bool {
    low.starts_with("bold") || low.parse::<f32>().is_ok_and(|n| n >= 600.0)
}
fn names(s: &str) -> String {
    s.replace(['"', '\''], "")
}
fn say(k: &str, v: &str, out: &mut Vec<Says>) {
    let low = v.to_ascii_lowercase();
    if matches!(low.as_str(), "inherit" | "unset" | "revert") {
        return;
    }
    match k {
        "font-weight" => out.push(Says::Bold(bold(&low))),
        "font-style" => out.push(Says::Italic(low.starts_with("italic") || low.starts_with("oblique"))),
        "text-decoration" | "text-decoration-line" => out.push(Says::Line(low.contains("underline"), low.contains("line-through"))),
        "color" if matches!(low.as_str(), "windowtext" | "initial" | "auto") => out.push(Says::Ink(None)),
        "color" => out.extend(colour(v).filter(|c| c.a > 0.02).map(|c| Says::Ink(Some(c)))),
        "background" | "background-color" => out.extend(back(v).filter(|c| c.a > 0.02).map(Says::Back)),
        "font-family" => out.push(Says::Family(names(v))),
        "font-size" => out.extend(size(v).map(Says::Size)),
        "font" => {
            if let Some(f) = font(v) {
                out.extend([Says::Italic(f.style != "normal"), Says::Bold(bold(&f.weight)), Says::Family(names(&f.family))]);
                out.extend(size(&f.size).map(Says::Size));
            }
        }
        "direction" => out.push(Says::Runs(Some(low == "rtl"))),
        "text-align" => out.extend(edge(&low)),
        _ => {}
    }
}
fn edge(low: &str) -> Option<Says> {
    Some(Says::At(match low.trim_start_matches("-webkit-").trim_start_matches("-moz-") {
        "left" => At::Is(Edge::Left),
        "right" => At::Is(Edge::Right),
        "center" | "middle" => At::Is(Edge::Centre),
        "start" | "justify" => At::Start,
        "end" => At::End,
        _ => return None,
    }))
}
impl<'a> Styles<'a> {
    /// How letters look in there, given how they look around it, and where its lines begin.
    pub fn worn(&mut self, t: &'a Tree, id: Id, around: &Look, place: Place) -> (Look, Place) {
        let (mut l, mut p) = (around.clone(), place);
        let name = t.name(id);
        let mut says = vec![];
        for (k, v) in of_tag(name) {
            say(&k, &v, &mut says);
        }
        match name {
            "a" if t.attr(id, "href").is_some() => {
                l.link = true;
                says.extend([Says::Line(true, false), Says::Ink(Some(rgb(0x0563c1)))]);
            }
            "font" => {
                says.extend(t.attr(id, "face").map(|f| Says::Family(names(f))));
                says.extend(t.attr(id, "color").and_then(old_colour).map(|c| Says::Ink(Some(c))));
                if let Some(s) = t.attr(id, "size") {
                    // `+2`: so much larger than the usual three.
                    let n = s.trim().trim_start_matches('+').parse::<i32>().ok().map(|n| if s.trim().starts_with(['+', '-']) { n.saturating_add(3) } else { n });
                    says.extend(n.map(|n| Says::Size(Size::Points([7.5, 10.0, 12.0, 13.5, 18.0, 24.0, 36.0][n.clamp(1, 7) as usize - 1]))));
                }
            }
            "ins" => says.push(Says::Line(true, false)),
            "cite" | "dfn" | "var" | "address" => says.push(Says::Italic(true)),
            "code" | "pre" | "kbd" | "samp" | "tt" => says.extend([Says::Family("Consolas,monospace".into()), Says::Size(Size::Times(0.85))]),
            "small" | "sub" | "sup" => says.push(Says::Size(Size::Times(0.8))),
            "big" => says.push(Says::Size(Size::Times(1.2))),
            "mark" => says.push(Says::Back(rgb(0xffff00))),
            "center" => says.push(Says::At(At::Is(Edge::Centre))),
            "table" => p.at = None,
            _ => {}
        }
        says.extend(t.attr(id, "bgcolor").and_then(old_colour).map(Says::Back));
        if name != "table" && name != "img" {
            says.extend(t.attr(id, "align").and_then(|a| edge(&a.to_ascii_lowercase())));
        }
        says.extend(t.attr(id, "dir").map(|d| Says::Runs(Some(d.eq_ignore_ascii_case("rtl")).filter(|_| !d.eq_ignore_ascii_case("auto")))));
        let style = t.attr(id, "style").map(|s| {
            self.0
                .entry(s)
                .or_insert_with(|| {
                    let mut out = vec![];
                    decls(s).iter().for_each(|(k, v)| say(k, v, &mut out));
                    Rc::new(out)
                })
                .clone()
        });
        let mut line = (false, false);
        for s in says.iter().chain(style.iter().flat_map(|s| s.iter())) {
            match s {
                Says::Bold(on) => l.bold = *on,
                Says::Italic(on) => l.italic = *on,
                Says::Line(u, s) => line = (*u, *s),
                Says::Ink(c) => l.colour = *c,
                Says::Back(c) => l.back = Some(over(*c, l.back)),
                Says::Family(f) => l.family.clone_from(f),
                Says::Size(Size::Points(n)) => l.size = *n,
                Says::Size(Size::Times(n)) => l.size = around.size * n,
                Says::Runs(r) => p.rtl = *r,
                Says::At(a) => p.at = Some(*a),
            }
        }
        l.colour = l.colour.map(|c| over(c, l.back));
        (l.under, l.strike) = (l.under || line.0, l.strike || line.1);
        // As exactly as it is written down.
        l.size = (l.size.clamp(1.0, 400.0) * 100.0).round() / 100.0;
        (l, p)
    }
}
/// What is seen of a colour that lets through what is behind it. Behind everything is paper.
fn over(c: Color, behind: Option<Color>) -> Color {
    if c.a >= 1.0 {
        return c;
    }
    round(behind.unwrap_or(rgb(0xffffff)).mix(Color { a: 1.0, ..c }, c.a))
}
/// As it can be written down.
fn round(c: Color) -> Color {
    Color::parse(&c.hex()).unwrap_or(c)
}
/// The same looks for a new text.
pub(crate) fn as_style(l: &Look) -> Vec<(String, String)> {
    let line = [(l.under && !l.link, "underline"), (l.strike, "line-through")].iter().filter(|x| x.0).map(|x| x.1).collect::<Vec<_>>().join(" ");
    let some = |on: bool, s: &str| if on { s.to_string() } else { String::new() };
    [
        ("font-size", format!("{}pt", (l.size * 100.0).round() / 100.0)),
        ("font-family", l.family.clone()),
        ("font-weight", some(l.bold, "bold")),
        ("font-style", some(l.italic, "italic")),
        ("text-decoration", line),
        ("color", l.colour.filter(|_| !l.link).map(Color::hex).unwrap_or_default()),
        ("background-color", l.back.map(Color::hex).unwrap_or_default()),
    ]
    .into_iter()
    .filter(|m| !m.1.is_empty())
    .map(|(k, s)| (k.to_string(), s))
    .collect()
}

/// Whether a letter runs from right to left. `None`: a sign that goes either way.
fn strong(c: char) -> Option<bool> {
    match c as u32 {
        0x200e => Some(false),
        0x200f | 0x61c => Some(true),
        0x600..=0x607 | 0x60c..=0x60f | 0x610..=0x61a | 0x64b..=0x66a | 0x670 | 0x6d6..=0x6e4 | 0x6e7..=0x6ed | 0x6f0..=0x6f9 | 0x591..=0x5bd => None,
        0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfefe | 0x1_0800..=0x1_0fff | 0x1_e800..=0x1_efff => Some(true),
        _ => c.is_alphabetic().then_some(false),
    }
}
/// On which side the lines of a text begin: as it is said of them in `said`, which has the first sign of each such line, or else as
/// their first letter runs. A line without any goes with the one before it. `rtl`: if there is no letter in the whole text.
pub(crate) fn sides(text: &str, said: &[(usize, Place)], rtl: bool) -> Vec<Side> {
    let (mut all, mut at, mut said) = (vec![], 0, said.iter().peekable());
    for l in text.split('\n') {
        let n = l.chars().count();
        while said.peek().is_some_and(|s| s.0 < at) {
            said.next();
        }
        let place = said.peek().filter(|s| s.0 == at).map(|s| s.1).unwrap_or_default();
        all.push((at, at + n + 1, place.rtl.or_else(|| l.chars().find_map(strong)), place.at));
        at += n + 1;
    }
    let mut now = all.iter().find_map(|l| l.2).unwrap_or(rtl);
    let mut out: Vec<Side> = vec![];
    for (from, to, runs, at) in all {
        now = runs.unwrap_or(now);
        let edge = match at.unwrap_or(At::Start) {
            At::Is(e) => e,
            At::Start if now => Edge::Right,
            At::End if !now => Edge::Right,
            _ => Edge::Left,
        };
        match out.last_mut().filter(|s| (s.rtl, s.edge) == (now, edge)) {
            Some(s) => s.to = to,
            None => out.push(Side { from, to, rtl: now, edge }),
        }
    }
    if let Some(l) = out.last_mut() {
        l.to -= 1;
    }
    out
}
/// The same for a text without looks.
pub fn plain_sides(text: &str, rtl: bool) -> Vec<Side> {
    sides(text, &[], rtl)
}

/// The colours that have names.
const NAMES: &str = "\
    aliceblue=f0f8ff antiquewhite=faebd7 aqua=00ffff aquamarine=7fffd4 azure=f0ffff beige=f5f5dc bisque=ffe4c4 black=000000 blanchedalmond=ffebcd blue=0000ff blueviolet=8a2be2 brown=a52a2a \
    burlywood=deb887 cadetblue=5f9ea0 chartreuse=7fff00 chocolate=d2691e coral=ff7f50 cornflowerblue=6495ed cornsilk=fff8dc crimson=dc143c cyan=00ffff darkblue=00008b darkcyan=008b8b \
    darkgoldenrod=b8860b darkgray=a9a9a9 darkgreen=006400 darkgrey=a9a9a9 darkkhaki=bdb76b darkmagenta=8b008b darkolivegreen=556b2f darkorange=ff8c00 darkorchid=9932cc darkred=8b0000 \
    darksalmon=e9967a darkseagreen=8fbc8f darkslateblue=483d8b darkslategray=2f4f4f darkslategrey=2f4f4f darkturquoise=00ced1 darkviolet=9400d3 deeppink=ff1493 deepskyblue=00bfff \
    dimgray=696969 dimgrey=696969 dodgerblue=1e90ff firebrick=b22222 floralwhite=fffaf0 forestgreen=228b22 fuchsia=ff00ff gainsboro=dcdcdc ghostwhite=f8f8ff gold=ffd700 goldenrod=daa520 \
    gray=808080 green=008000 greenyellow=adff2f grey=808080 honeydew=f0fff0 hotpink=ff69b4 indianred=cd5c5c indigo=4b0082 ivory=fffff0 khaki=f0e68c lavender=e6e6fa lavenderblush=fff0f5 \
    lawngreen=7cfc00 lemonchiffon=fffacd lightblue=add8e6 lightcoral=f08080 lightcyan=e0ffff lightgoldenrodyellow=fafad2 lightgray=d3d3d3 lightgreen=90ee90 lightgrey=d3d3d3 lightpink=ffb6c1 \
    lightsalmon=ffa07a lightseagreen=20b2aa lightskyblue=87cefa lightslategray=778899 lightslategrey=778899 lightsteelblue=b0c4de lightyellow=ffffe0 lime=00ff00 limegreen=32cd32 \
    linen=faf0e6 magenta=ff00ff maroon=800000 mediumaquamarine=66cdaa mediumblue=0000cd mediumorchid=ba55d3 mediumpurple=9370db mediumseagreen=3cb371 mediumslateblue=7b68ee \
    mediumspringgreen=00fa9a mediumturquoise=48d1cc mediumvioletred=c71585 midnightblue=191970 mintcream=f5fffa mistyrose=ffe4e1 moccasin=ffe4b5 navajowhite=ffdead navy=000080 \
    oldlace=fdf5e6 olive=808000 olivedrab=6b8e23 orange=ffa500 orangered=ff4500 orchid=da70d6 palegoldenrod=eee8aa palegreen=98fb98 paleturquoise=afeeee palevioletred=db7093 \
    papayawhip=ffefd5 peachpuff=ffdab9 peru=cd853f pink=ffc0cb plum=dda0dd powderblue=b0e0e6 purple=800080 rebeccapurple=663399 red=ff0000 rosybrown=bc8f8f royalblue=4169e1 \
    saddlebrown=8b4513 salmon=fa8072 sandybrown=f4a460 seagreen=2e8b57 seashell=fff5ee sienna=a0522d silver=c0c0c0 skyblue=87ceeb slateblue=6a5acd slategray=708090 slategrey=708090 \
    snow=fffafa springgreen=00ff7f steelblue=4682b4 tan=d2b48c teal=008080 thistle=d8bfd8 tomato=ff6347 turquoise=40e0d0 violet=ee82ee wheat=f5deb3 white=ffffff whitesmoke=f5f5f5 \
    yellow=ffff00 yellowgreen=9acd32";

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colours_are_read_however_they_are_written() {
        for (s, want) in [
            ("#C00000", "#c00000"),
            ("#f00", "#ff0000"),
            ("rgb(1, 2, 3)", "#010203"),
            ("rgb(100% 0% 0%)", "#ff0000"),
            ("hsl(0,100%,50%)", "#ff0000"),
            ("hsl(120deg 100% 25%)", "#008000"),
            ("DarkRed", "#8b0000"),
            ("rebeccapurple", "#663399"),
        ] {
            assert_eq!(colour(s).map(Color::hex).map(|h| h.to_lowercase()).as_deref(), Some(want), "{s}");
        }
        assert_eq!([colour("#ff000080"), colour("rgba(0,0,0,.5)"), colour("rgb(0 0 0 / 4%)")].map(|c| (c.unwrap().a * 100.0).round()), [50.0, 50.0, 4.0]);
        for bad in ["", "#", "#é12", "#12345", "rgb(nan,nan,nan)", "rgb(1,2)", "none", "transparent", "url(x)", "rgb(inf,0,0)", "var(--x)"] {
            assert_eq!(colour(bad), None, "{bad}");
        }
        assert_eq!(NAMES.split(' ').count(), 148);
        // What lets something through is as light as it was there.
        assert_eq!(over(Color { a: 0.5, ..rgb(0) }, None).hex(), rgb(0xffffff).mix(rgb(0), 0.5).hex());
        assert_eq!(back("#fff url(https://a.b) red"), Some(rgb(0xffffff)));
        assert_eq!(back("no-repeat rgb(1, 2, 3) none"), colour("#010203"));
        assert_eq!(back("linear-gradient(red, blue)"), None);
    }
    #[test]
    fn lines_begin_where_they_run_from() {
        let of = |t: &str, rtl| plain_sides(t, rtl).iter().map(|s| (s.from, s.to, s.rtl, s.edge)).collect::<Vec<_>>();
        assert_eq!(of("one\ntwo", true), [(0, 7, false, Edge::Left)]);
        assert_eq!(of("12:30 أحمد\n- ok\n\n3", false), [(0, 11, true, Edge::Right), (11, 18, false, Edge::Left)]);
        assert_eq!(of("3\n\nשלום", false), [(0, 7, true, Edge::Right)], "a line without letters goes with the others");
        assert_eq!((of("1", true), of("", false)), (vec![(0, 1, true, Edge::Right)], vec![(0, 0, false, Edge::Left)]));
        let said = |p| sides("abc", &[(0, p)], false)[0];
        assert_eq!(said(Place { rtl: Some(true), at: None }), Side { from: 0, to: 3, rtl: true, edge: Edge::Right });
        assert_eq!(said(Place { rtl: Some(true), at: Some(At::End) }).edge, Edge::Left);
        assert_eq!(said(Place { rtl: None, at: Some(At::Is(Edge::Centre)) }).edge, Edge::Centre);
    }
}
