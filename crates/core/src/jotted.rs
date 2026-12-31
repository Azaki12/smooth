//! What is in the text of a note besides words: boxes to tick, tags, and links. All of it is written as text, so it can be copied, searched
//! and edited like everything else. Places are counted in letters, as in a text field.

pub const OPEN: char = '☐';
pub const TICKED: char = '☑';

/// The lines with a box: where the box is, and whether it is ticked.
pub fn boxes(text: &str) -> Vec<(usize, bool)> {
    let mut at = 0;
    let mut v = vec![];
    for line in text.split('\n') {
        match line.chars().next() {
            Some(OPEN) => v.push((at, false)),
            Some(TICKED) => v.push((at, true)),
            _ => {}
        }
        at += line.chars().count() + 1;
    }
    v
}
/// How many are ticked, out of how many. `None`: there are none.
pub fn progress(text: &str) -> Option<(usize, usize)> {
    let b = boxes(text);
    (!b.is_empty()).then(|| (b.iter().filter(|b| b.1).count(), b.len()))
}
/// The box at that place the other way round.
pub fn tick(text: &str, at: usize) -> String {
    let turn = |c| match c {
        OPEN => TICKED,
        TICKED => OPEN,
        c => c,
    };
    text.chars().enumerate().map(|(i, c)| if i == at { turn(c) } else { c }).collect()
}
/// For the next time: nothing is ticked.
pub fn untick(text: &str) -> String {
    each(text, |_, l| l.strip_prefix(TICKED).map_or(l.into(), |r| format!("{OPEN}{r}")))
}
fn each(text: &str, f: impl Fn(usize, &str) -> String) -> String {
    text.split('\n').enumerate().map(|(i, l)| f(i, l)).collect::<Vec<_>>().join("\n")
}
/// A line without what makes it one of a list.
pub fn plain(line: &str) -> &str {
    let l = line.trim();
    [OPEN, TICKED, '•', '–', '-', '*'].iter().find_map(|m| l.strip_prefix(*m).filter(|r| r.is_empty() || r.starts_with(' '))).unwrap_or(l).trim()
}
fn boxed(line: &str) -> bool {
    line.starts_with([OPEN, TICKED])
}
/// Boxes for these lines, or none if they have some already. `among`: the first and the last place that are meant; without it all of
/// them are, except for a heading above.
pub fn listed(text: &str, among: Option<(usize, usize)>) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let line_of = |at: usize| text.chars().take(at).filter(|c| *c == '\n').count();
    let written = lines.iter().filter(|l| !l.trim().is_empty()).count();
    let head = lines.iter().position(|l| !l.trim().is_empty()).filter(|i| written > 1 && plain(lines[*i]) == lines[*i].trim());
    let meant = |i: usize| match among {
        Some((a, b)) => (line_of(a)..=line_of(b)).contains(&i),
        None => Some(i) != head || boxed(lines[i]),
    };
    let one = written == 0 || among.is_some_and(|(a, b)| line_of(a) == line_of(b));
    let whole = lines.iter().enumerate().filter(|(i, l)| meant(*i) && (one || !l.trim().is_empty())).all(|(_, l)| boxed(l));
    each(text, |i, l| match (meant(i), whole) {
        (true, true) => plain(l).into(),
        (true, false) if boxed(l) || !one && l.trim().is_empty() => l.into(),
        (true, false) => format!("{OPEN} {}", plain(l)),
        _ => l.into(),
    })
}
/// The line that place is on, and where it begins.
fn line_at(text: &str, at: usize) -> (usize, String) {
    let before: Vec<char> = text.chars().take(at).collect();
    let from = before.iter().rposition(|c| *c == '\n').map_or(0, |i| i + 1);
    (from, text.chars().skip(from).take_while(|c| *c != '\n').collect())
}
/// What Enter means there: a list goes on, and ends with a line that has nothing on it. How many letters before that place go, and
/// what comes in for them.
pub fn enter(text: &str, at: usize) -> (usize, String) {
    let (from, line) = line_at(text, at);
    match boxed(&line) && at > from {
        true if plain(&line).is_empty() => (at - from, String::new()),
        true => (0, format!("\n{OPEN} ")),
        false => (0, "\n".into()),
    }
}
/// `[] ` at the beginning of a line is a box, once the space is there. The same as above, or nothing.
pub fn typed(text: &str, at: usize) -> Option<(usize, String)> {
    let (from, line) = line_at(text, at);
    let head: String = line.chars().take(at - from).collect();
    let sign = match head.as_str() {
        "[] " | "[ ] " | "- [ ] " => OPEN,
        "[x] " | "[X] " | "- [x] " => TICKED,
        _ => return None,
    };
    Some((at - from, format!("{sign} ")))
}

/// `ff8800` and `fff` are colours. `add` is a word.
fn is_colour(t: &str) -> bool {
    let first = t.chars().next();
    matches!(t.len(), 3 | 6 | 8) && t.chars().all(|c| c.is_ascii_hexdigit()) && (t.contains(|c: char| c.is_ascii_digit()) || t.chars().all(|c| Some(c) == first))
}
/// Words with a `#` before them, small, each once.
pub fn tags(text: &str) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for w in text.split_whitespace().filter_map(|w| w.strip_prefix('#')) {
        let t: String = w.chars().take_while(|c| c.is_alphanumeric() || matches!(c, '-' | '_')).collect::<String>().to_lowercase();
        // The large Turkish İ is an i with a dot of its own then.
        let t = t.replace("i\u{307}", "i");
        if t.chars().next().is_some_and(char::is_alphabetic) && !is_colour(&t) && !v.contains(&t) {
            v.push(t);
        }
    }
    v
}

/// What a file ends with. After one of these a path is over, unless a folder is called like that.
const ENDS: &str = " txt md pdf doc docx xls xlsx csv ppt pptx odt ods odp rtf eml png jpg jpeg gif webp bmp svg heic tif tiff psd dwg mp3 wav flac m4a mp4 mkv avi mov webm zip 7z rar gz iso exe msi lnk url bat cmd ps1 py js ts rs html htm json xml yml yaml toml ini log ";

/// Pages and files that are named in it, each once, in the form Windows opens them.
pub fn links(text: &str) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for line in text.lines() {
        let line: Vec<char> = line.chars().collect();
        let mut from = 0;
        let mut found = vec![];
        while let Some((at, to, p)) = path(&line, from) {
            found.extend(pages(&line[from..at]));
            found.extend(p);
            from = to;
        }
        found.extend(pages(&line[from..]));
        for l in found {
            if !v.contains(&l) {
                v.push(l);
            }
        }
    }
    v
}
fn pages(line: &[char]) -> Vec<String> {
    let line: String = line.iter().collect();
    let one = |w: &str| {
        let mut w = w.trim_start_matches(['(', '<', '[', '"', '\'', '„', '“', '«']);
        // A bracket that was opened in the address belongs to it.
        let open = |w: &str| w.matches('(').count() >= w.matches(')').count();
        while w.ends_with(['.', ',', ';', ':', '!', '?', '>', ']', '"', '\'', '”', '“', '»']) || w.ends_with(')') && !open(w) {
            w = &w[..w.char_indices().next_back().map_or(0, |c| c.0)];
        }
        let low = w.to_lowercase();
        let rest = low.strip_prefix("https://").or(low.strip_prefix("http://")).or(low.strip_prefix("www."))?;
        (rest.contains('.') || rest.starts_with("localhost")).then(|| if low.starts_with("www.") { format!("https://{w}") } else { w.into() })
    };
    line.split_whitespace().filter_map(one).collect()
}
/// The next path on a line: where it begins, where to go on, and the path itself if it is one. There are spaces in some, so it goes on to
/// what a file ends with, to the next path, or to the end of the line.
fn path(c: &[char], after: usize) -> Option<(usize, usize, Option<String>)> {
    let drive = |i: usize| c[i].is_ascii_alphabetic() && c.get(i + 1) == Some(&':') && c.get(i + 2) == Some(&'\\') && c.get(i + 3).is_some_and(|c| !c.is_whitespace());
    let share = |i: usize| c[i] == '\\' && c.get(i + 1) == Some(&'\\') && c.get(i + 2).is_some_and(|c| c.is_alphanumeric());
    let begins = |i: &usize| (*i == 0 || !c[i - 1].is_alphanumeric() && c[i - 1] != '/' && c[i - 1] != '\\') && (drive(*i) || share(*i));
    let from = (after..c.len()).find(begins)?;
    let find = |a: usize, b: usize, x: char| (a..b).find(|i| c[*i] == x);
    // In quotation marks it says where it ends.
    let quoted = from.checked_sub(1).filter(|i| c[*i] == '"').and_then(|_| find(from, c.len(), '"'));
    let next = (from + 2..c.len()).find(begins).unwrap_or(c.len());
    let over = |i: usize| c.get(i).is_none_or(|x| x.is_whitespace() || matches!(x, ',' | ';' | ':' | '!' | '?' | ')' | ']'));
    let file = |dot: &usize| {
        let end: String = c[dot + 1..next].iter().take_while(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        let to = dot + 1 + end.chars().count();
        let ends = !end.is_empty() && ENDS.contains(&format!(" {end} ")) && (over(to) || c[to] == '.' && over(to + 1));
        (ends && find(to, next, '\\').is_none()).then_some(to)
    };
    let to = quoted.or_else(|| (from..next).filter(|i| c[*i] == '.').find_map(|i| file(&i))).unwrap_or(next);
    let p: String = c[from..to].iter().collect();
    let p = p.trim().trim_end_matches([',', ';']);
    let good = !p.contains(['<', '>', '|', '"', '?', '*', '/']) && p.chars().filter(|c| *c == ':').count() < 2;
    Some((from, if good { to } else { from + 2 }, good.then(|| p.into())))
}
/// How a link is called where there is little room: the site, or the file.
pub fn short(link: &str) -> &str {
    if link.contains(":\\") || link.starts_with("\\\\") {
        return link.trim_end_matches('\\').rsplit('\\').next().filter(|s| !s.is_empty()).unwrap_or(link);
    }
    let l = link.split_once("://").map_or(link, |x| x.1);
    l.strip_prefix("www.").unwrap_or(l).split(['/', '?', '#']).next().unwrap_or(l)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boxes_are_ticked_and_counted() {
        let t = "Trip\n☐ boots\n☑ torch\nżółć ☐ no\n☐";
        assert_eq!(boxes(t), [(5, false), (13, true), (31, false)]);
        assert_eq!(progress(t), Some((1, 3)));
        assert_eq!(progress("a\nb"), None);
        assert_eq!(tick(&tick(t, 5), 13), "Trip\n☑ boots\n☐ torch\nżółć ☐ no\n☐");
        assert_eq!(tick(t, 2), t, "there is none");
        assert_eq!(untick("☑ a\n☑ b\nc ☑"), "☐ a\n☐ b\nc ☑");
    }
    #[test]
    fn a_text_becomes_a_list_and_a_text_again() {
        let list = listed("Shopping\n– milk\ncoffee\n\n• lemons", None);
        assert_eq!(list, "Shopping\n☐ milk\n☐ coffee\n\n☐ lemons");
        assert_eq!(listed(&list, None), "Shopping\nmilk\ncoffee\n\nlemons");
        assert_eq!(listed("milk", None), "☐ milk", "one line is no heading");
        assert_eq!(listed("– milk\n– tea", None), "☐ milk\n☐ tea", "and neither is the first of a list");
        assert_eq!(listed("", None), "☐ ");
        assert_eq!(listed("a\n☑ b\nc", None), "a\n☑ b\n☐ c", "what is ticked stays so");
        // Only the lines somebody has chosen.
        assert_eq!(listed("a\nb\nc", Some((2, 3))), "a\n☐ b\nc");
        assert_eq!(listed("a\nb\nc", Some((0, 2))), "☐ a\n☐ b\nc");
        assert_eq!(listed("a\n☐ b\nc", Some((3, 3))), "a\nb\nc");
    }
    fn put(text: &str, at: usize, (gone, new): (usize, String)) -> String {
        let c: Vec<char> = text.chars().collect();
        c[..at - gone].iter().collect::<String>() + &new + &c[at..].iter().collect::<String>()
    }
    #[test]
    fn a_list_goes_on_until_a_line_is_empty() {
        let go = |t: &str, at: usize| put(t, at, enter(t, at));
        assert_eq!(go("☐ milk", 6), "☐ milk\n☐ ");
        assert_eq!(go("☑ milk", 6), "☑ milk\n☐ ", "the next one is not ticked");
        assert_eq!(go("☐ milk\n☐ ", 9), "☐ milk\n");
        assert_eq!(go("milk", 4), "milk\n");
        assert_eq!(go("☐ milk", 0), "\n☐ milk", "a line above it");
        let read = |t: &str| typed(t, t.chars().count()).map(|x| put(t, t.chars().count(), x));
        assert_eq!(read("a\n[] "), Some("a\n☐ ".into()));
        assert_eq!(read("[x] "), Some("☑ ".into()));
        assert_eq!(read("a [] "), None);
        assert_eq!(read("[]"), None);
    }
    #[test]
    fn tags_are_words_with_a_sign() {
        assert_eq!(tags("Call Bo #Work, #home. #work #1 C# a#b #żółw-2 #"), ["work", "home", "żółw-2"]);
        assert_eq!(tags("#fff #ff8800 #A1B2C3D4 #add #decade #b2b-1 #İş #c++"), ["add", "decade", "b2b-1", "iş", "c"]);
    }
    #[test]
    fn links_are_found_in_what_somebody_writes() {
        assert_eq!(links("see (https://a.example/x?y=1), or www.b.example. And https://a.example/x?y=1!"), ["https://a.example/x?y=1", "https://www.b.example"]);
        assert_eq!(links("plan: C:\\My Files\\The plan.docx\n\\\\nas\\films"), ["C:\\My Files\\The plan.docx", "\\\\nas\\films"]);
        assert_eq!(links("open \"D:\\a b.txt\" first"), ["D:\\a b.txt"]);
        assert_eq!(
            links("https://en.example/Rust_(language), (https://en.example/Go_(game)) and (www.c.example)"),
            ["https://en.example/Rust_(language)", "https://en.example/Go_(game)", "https://www.c.example"]
        );
        assert_eq!(links("see C:\\Users\\a\\plan.docx for the plan, https://a.example/x"), ["C:\\Users\\a\\plan.docx", "https://a.example/x"]);
        assert_eq!(links("C:\\a.txt, C:\\b c.PDF. D:\\one; E:\\two"), ["C:\\a.txt", "C:\\b c.PDF", "D:\\one", "E:\\two"]);
        assert_eq!(links("C:\\v1.2 final\\old.zip files\\a.tar.gz"), ["C:\\v1.2 final\\old.zip files\\a.tar.gz"], "a folder is called like a file");
        assert!(links("e.g. 3:15, C:\\ http:// https://x and/or file.txt \\n").is_empty());
        assert_eq!(["https://www.a.example/x", "C:\\My Files\\The plan.docx", "\\\\nas\\films\\"].map(short), ["a.example", "The plan.docx", "films"]);
    }
    #[test]
    fn a_line_is_read_without_its_sign() {
        assert_eq!(["☐ milk", "  – tea ", "-5 °C", "*", "☑"].map(plain), ["milk", "tea", "-5 °C", "", ""]);
    }
}
