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
        self.written(t, crate::i18n::language_code())
    }
    fn written(self, t: &str, language: &str) -> String {
        let turkish = language == "tr";
        match self {
            How::Plain => t.into(),
            How::Upper => t.chars().flat_map(|c| large(c, turkish).chars().collect::<Vec<_>>()).collect(),
            How::Lower => small(t, turkish),
            How::Sentence => sentence(&small(t, turkish), language),
            How::Title => title(&small(t, turkish), turkish),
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

/// In Turkish the i keeps its dot when it grows, and there is another one without.
fn large(c: char, turkish: bool) -> String {
    if c == 'i' && turkish {
        return "İ".into();
    }
    c.to_uppercase().collect()
}
fn small(t: &str, turkish: bool) -> String {
    let t = t.replace('İ', "i");
    if turkish { t.replace('I', "ı") } else { t }.to_lowercase()
}
fn sentence(t: &str, language: &str) -> String {
    let (english, turkish) = (language == "en", language == "tr");
    let mut out = String::with_capacity(t.len());
    // A full stop inside a number or an address ends nothing: it takes a space or a new line after it.
    let (mut start, mut ended) = (true, false);
    let mut before = ' ';
    for (at, c) in t.char_indices() {
        // "I think", but not "i.e."
        let mut rest = t[at + c.len_utf8()..].chars();
        let next = rest.next();
        let alone = |n: char| !n.is_alphanumeric() && n != '_' && !(n == '.' && rest.next().is_some_and(char::is_alphanumeric));
        let me = english && c == 'i' && !before.is_alphanumeric() && !matches!(before, '.' | '_' | '-' | '/' | '@') && next.is_none_or(alone) && !matches!(next, Some('-' | '/' | '@' | ')'));
        before = c;
        start |= c == '\n' || ended && c.is_whitespace();
        if !c.is_whitespace() {
            // Quotes and brackets may stand between them.
            ended = matches!(c, '.' | '!' | '?' | '…' | '؟' | '。') || ended && matches!(c, '"' | '\'' | ')' | ']' | '”' | '’' | '»');
        }
        if me || start && c.is_alphanumeric() {
            out += &large(c, turkish);
            start = false;
        } else {
            out.push(c);
        }
    }
    out
}
fn title(t: &str, turkish: bool) -> String {
    let mut inside = false;
    let mut out = String::with_capacity(t.len());
    for c in t.chars() {
        let letter = c.is_alphanumeric();
        if letter && !inside {
            out += &large(c, turkish);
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
    fn a_letter_that_is_a_word() {
        let of = |h: How, t: &str| h.written(t, "en");
        assert_eq!(of(How::Sentence, "yes. I THINK so, and i'm sure i can (i, too)."), "Yes. I think so, and I'm sure I can (I, too).");
        assert_eq!(of(How::Sentence, "one, i.e., two: i-beam, wi-fi, a/i, part (i)"), "One, i.e., two: i-beam, wi-fi, a/i, part (i)");
        assert_eq!((of(How::Lower, "İZMİR"), of(How::Upper, "istanbul")), ("izmir".into(), "ISTANBUL".into()));
    }
    #[test]
    fn turkish_has_two_of_them() {
        let of = |h: How, t: &str| h.written(t, "tr");
        assert_eq!((of(How::Upper, "istanbul ılık"), of(How::Lower, "İZMİR ILIK")), ("İSTANBUL ILIK".into(), "izmir ılık".into()));
        assert_eq!((of(How::Title, "İZMİR iyi"), of(How::Sentence, "iyi. i")), ("İzmir İyi".into(), "İyi. İ".into()));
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
