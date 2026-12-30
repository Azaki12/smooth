//! Buttons of one's own on the bar, and what somebody means by what they have written for one.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Does {
    /// The target is the id of an app.
    App,
    /// A website, or any other address a program has registered for.
    #[default]
    Link,
    /// A file or a folder.
    Path,
    /// A program with what it is told.
    Command,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Button {
    pub id: u32,
    pub name: String,
    pub target: String,
    pub does: Does,
}
/// More would take the bar.
pub const MOST: usize = 12;

/// The scheme of an address. One letter before the colon is a drive.
fn scheme(t: &str) -> Option<&str> {
    let (s, rest) = t.split_once(':')?;
    // `example.com:8080` has a port there.
    let port = rest.split(['/', '?', '#']).next().is_some_and(|p| p.parse::<u16>().is_ok());
    let good = s.len() > 1 && !(port && (s.contains('.') || s == "localhost")) && s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    good.then_some(s)
}
/// `github.com/me`, but not `notes.txt` or `tool.exe`.
fn site(t: &str) -> bool {
    const FILES: [&str; 12] = ["exe", "bat", "cmd", "com", "ps1", "msi", "lnk", "txt", "pdf", "docx", "xlsx", "msc"];
    let host = t.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once(':').filter(|h| h.1.parse::<u16>().is_ok()).map_or(host, |h| h.0);
    let Some((name, end)) = host.rsplit_once('.') else { return false };
    let bare = t.len() == host.len();
    let letters = |s: &str| s.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '.');
    !name.is_empty() && letters(host) && end.chars().count() > 1 && end.chars().all(char::is_alphabetic) && !(bare && end != "com" && FILES.contains(&end.to_lowercase().as_str()))
}
/// `%USERPROFILE%\Documents` as it is on this computer. What nobody knows stays as it is.
pub fn expand(t: &str, var: impl Fn(&str) -> Option<String>) -> String {
    let (mut out, mut rest) = (String::new(), t);
    while let Some((before, after)) = rest.split_once('%') {
        out += before;
        match after.split_once('%').and_then(|(name, next)| Some((var(name).filter(|_| !name.is_empty())?, next))) {
            Some((v, next)) => (out, rest) = (out + &v, next),
            None => (out, rest) = (out + "%", after),
        }
    }
    out + rest
}
/// A program and what it is told, which starts after its name or after the quotes around it.
pub fn command(t: &str) -> (String, String) {
    let t = t.trim();
    let (exe, args) = match t.strip_prefix('"') {
        Some(rest) => rest.split_once('"').unwrap_or((rest, "")),
        None => t.split_once(char::is_whitespace).unwrap_or((t, "")),
    };
    (exe.into(), args.trim().into())
}
/// What is meant: something that is there, an app by its name, a website, or else a command.
pub fn understand(text: &str, there: impl Fn(&str) -> bool, app: impl Fn(&str) -> Option<String>) -> Option<(Does, String)> {
    let text = text.trim();
    // Explorer copies paths in quotes.
    let bare = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')).filter(|t| !t.contains('"')).unwrap_or(text);
    if bare.is_empty() {
        return None;
    }
    if scheme(bare).is_some() && !bare.contains(char::is_whitespace) {
        return Some((Does::Link, bare.into()));
    }
    if (bare.contains('\\') || bare.contains('/')) && there(bare) {
        return Some((Does::Path, bare.into()));
    }
    if let Some(id) = app(bare) {
        return Some((Does::App, id));
    }
    if bare == "localhost" || bare.starts_with("localhost:") || bare.starts_with("localhost/") {
        return Some((Does::Link, format!("http://{bare}")));
    }
    if site(bare) {
        return Some((Does::Link, format!("https://{bare}")));
    }
    Some((Does::Command, text.into()))
}
/// What it goes by as long as nobody has named it. An app has a name of its own.
pub fn name(does: Does, target: &str) -> String {
    let stem = |p: &str| {
        let last = p.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or("").to_string();
        last.rsplit_once('.').map(|x| x.0.to_string()).filter(|s| !s.is_empty()).unwrap_or(last)
    };
    match does {
        Does::App => target.into(),
        Does::Path => stem(target),
        Does::Command => stem(&command(target).0),
        Does::Link => {
            let rest = target.split_once("://").map_or(target, |t| t.1);
            let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
            host.strip_prefix("www.").unwrap_or(host).into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn means(t: &str) -> Option<(Does, String)> {
        let there = |p: &str| [r"C:\Users\me\My plans", r"C:\tool.exe", "D:/films"].contains(&p);
        understand(t, there, |n| n.eq_ignore_ascii_case("Paint").then(|| "paint-id".into()))
    }
    #[test]
    fn it_knows_what_is_meant() {
        let is = |t: &str, d: Does, to: &str| assert_eq!(means(t), Some((d, to.into())), "{t}");
        is("https://example.com/a?b=c", Does::Link, "https://example.com/a?b=c");
        is(" example.com/a ", Does::Link, "https://example.com/a");
        is("sub.example.org", Does::Link, "https://sub.example.org");
        is("localhost:3000", Does::Link, "http://localhost:3000");
        is("example.com:8080/x", Does::Link, "https://example.com:8080/x");
        is("ms-settings:display", Does::Link, "ms-settings:display");
        is("mailto:someone@example.com", Does::Link, "mailto:someone@example.com");
        is(r#""C:\Users\me\My plans""#, Does::Path, r"C:\Users\me\My plans");
        is("D:/films", Does::Path, "D:/films");
        is(r"C:\tool.exe", Does::Path, r"C:\tool.exe");
        is("paint", Does::App, "paint-id");
        is("tool.exe -x", Does::Command, "tool.exe -x");
        is("notes.txt", Does::Command, "notes.txt");
        is(r"C:\tool.exe --all", Does::Command, r"C:\tool.exe --all");
        is(r#""C:\a b\c.exe" "d e""#, Does::Command, r#""C:\a b\c.exe" "d e""#);
        assert_eq!((means("  "), means("\"\"")), (None, None));
    }
    #[test]
    fn a_command_is_taken_apart() {
        for (t, exe, args) in [("shutdown /s /t 60", "shutdown", "/s /t 60"), (r#""C:\a b\c.exe"  "d e" f"#, r"C:\a b\c.exe", r#""d e" f"#), ("calc", "calc", ""), (r#""open"#, "open", "")] {
            assert_eq!(command(t), (exe.to_string(), args.to_string()));
        }
        let var = |n: &str| (n == "HOME").then(|| r"C:\me".to_string());
        assert_eq!(expand(r"%HOME%\a 100% %NO% %%", var), r"C:\me\a 100% %NO% %%");
    }
    #[test]
    fn it_has_a_name_without_one() {
        for (d, t, n) in [
            (Does::Link, "https://www.example.com/a", "example.com"),
            (Does::Link, "ms-settings:display", "ms-settings:display"),
            (Does::Path, r"C:\Users\me\Plans\", "Plans"),
            (Does::Path, r"C:\a\report.final.pdf", "report.final"),
            (Does::Command, r#""C:\a b\tool.exe" -x"#, "tool"),
        ] {
            assert_eq!(name(d, t), n);
        }
    }
}
