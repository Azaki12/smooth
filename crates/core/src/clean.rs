//! A copied text, written differently.
use crate::stash::StashKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Letters and nothing else. Files become their paths.
    Plain,
    Upper,
    Lower,
    /// As in a sentence: a capital letter only where one begins.
    Sentence,
    /// A capital letter at the start of every word.
    Title,
    OneLine,
    /// Without spaces at the ends of lines, several in a row, and more than one empty line.
    Tidy,
}
impl How {
    pub const ALL: [How; 7] = [How::Plain, How::Upper, How::Lower, How::Sentence, How::Title, How::OneLine, How::Tidy];

    pub fn of(self, t: &str) -> String {
        match self {
            How::Plain => t.into(),
            How::Upper => t.to_uppercase(),
            How::Lower => t.to_lowercase(),
            How::Sentence => sentence(&t.to_lowercase()),
            How::Title => title(&t.to_lowercase()),
            How::OneLine => t.split_whitespace().collect::<Vec<_>>().join(" "),
            How::Tidy => tidy(t),
        }
    }
    /// What there would be to paste, if it can be written like that at all.
    pub fn from(self, k: &StashKind) -> Option<String> {
        match k {
            StashKind::Text(t) => Some(self.of(t)),
            StashKind::Files(f) if self == How::Plain => Some(f.join("\r\n")),
            _ => None,
        }
    }
}

fn sentence(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    // A full stop inside a number or an address ends nothing: it takes a space or a new line after it.
    let (mut start, mut ended) = (true, false);
    for c in t.chars() {
        start |= c == '\n' || ended && c.is_whitespace();
        if !c.is_whitespace() {
            // Quotes and brackets may stand between them.
            ended = matches!(c, '.' | '!' | '?' | '…' | '؟' | '。') || ended && matches!(c, '"' | '\'' | ')' | ']' | '”' | '’' | '»');
        }
        if start && c.is_alphanumeric() {
            out.extend(c.to_uppercase());
            start = false;
        } else {
            out.push(c);
        }
    }
    out
}
fn title(t: &str) -> String {
    let mut inside = false;
    let mut out = String::with_capacity(t.len());
    for c in t.chars() {
        let letter = c.is_alphanumeric();
        if letter && !inside {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        // "don't" is one word.
        inside = letter || inside && matches!(c, '\'' | '’');
    }
    out
}
fn tidy(t: &str) -> String {
    let mut out: Vec<String> = vec![];
    for l in t.lines() {
        // What a line begins with has a meaning in a list or a program.
        let from = l.len() - l.trim_start().len();
        let l = l[..from].to_string() + &l[from..].split_whitespace().collect::<Vec<_>>().join(" ");
        let l = l.trim_end().to_string();
        if !l.is_empty() || out.last().is_some_and(|b| !b.is_empty()) {
            out.push(l);
        }
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out.join("\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn letters_large_and_small() {
        let t = "hello THERE. don't go! version 2.5 is \"new.\" ok\nłódź";
        assert_eq!(How::Upper.of("straße łódź"), "STRASSE ŁÓDŹ");
        assert_eq!(How::Lower.of("ŁÓDŹ Is"), "łódź is");
        assert_eq!(How::Sentence.of(t), "Hello there. Don't go! Version 2.5 is \"new.\" Ok\nŁódź");
        assert_eq!(How::Title.of(t), "Hello There. Don't Go! Version 2.5 Is \"New.\" Ok\nŁódź");
        assert_eq!(How::Sentence.of("  mail a@b.com now"), "  Mail a@b.com now");
        assert_eq!(How::Plain.of(t), t);
    }
    #[test]
    fn lines() {
        assert_eq!(How::OneLine.of(" one\r\ntwo  three\n\n four "), "one two three four");
        assert_eq!(How::Tidy.of("a   b  \r\n\r\n\r\n\n  - c\t d\n\n"), "a b\r\n\r\n  - c d");
        assert_eq!([How::Tidy.of("\n\n"), How::OneLine.of(""), How::Sentence.of(""), How::Title.of("")], [""; 4].map(String::from));
    }
    #[test]
    fn files_have_a_plain_form_and_pictures_have_none() {
        let f = StashKind::Files(vec!["a.txt".into(), "b.txt".into()]);
        assert_eq!(How::Plain.from(&f).as_deref(), Some("a.txt\r\nb.txt"));
        assert!(How::Upper.from(&f).is_none() && How::Plain.from(&StashKind::Image("x".into())).is_none());
    }
}
