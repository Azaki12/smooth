//! Finds the link to a video call in what a calendar says about an event. Anybody can send an invitation, so only the addresses of
//! known services count, and only those that lead into a call.

const LONGEST: usize = 2000;

/// The first one in a text.
pub fn link(text: &str) -> Option<String> {
    text.match_indices("https://").find_map(|(at, _)| {
        let rest = &text[at..];
        // As much of it as can be part of an address.
        let end = rest.find(|c: char| !c.is_ascii_graphic() || matches!(c, '"' | '<' | '>' | '\\' | '^' | '`' | '{' | '|' | '}' | '\'')).unwrap_or(rest.len());
        let url = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '*', '_']);
        (url.len() <= LONGEST).then(|| if joins(url) { Some(url.to_owned()) } else { unwrapped(url) }).flatten()
    })
}
/// The text without that link, for a title that has one in it.
pub fn without(text: &str, link: &str) -> String {
    let t = text.replacen(link, "", 1).split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        text.into()
    } else {
        t
    }
}

fn parts(url: &str) -> Option<(String, &str)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    // `https://meet.google.com@elsewhere.example` leads elsewhere.
    let plain = !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    plain.then(|| (host.to_ascii_lowercase(), path))
}
fn joins(url: &str) -> bool {
    let Some((host, path)) = parts(url) else { return false };
    let path = path.to_ascii_lowercase();
    let of = |name: &str| host == name || host.strip_suffix(name).is_some_and(|h| h.ends_with('.'));
    let begins = |all: &[&str]| all.iter().any(|p| path.strip_prefix(p).is_some_and(|rest| !rest.is_empty()));
    if of("zoom.us") || of("zoomgov.com") || of("zoom.com") {
        // Others are about numbers to dial, or about Zoom.
        begins(&["/j/", "/my/", "/s/", "/w/", "/wc/", "/meeting/"])
    } else if ["teams.microsoft.com", "teams.live.com", "teams.cloud.microsoft", "gov.teams.microsoft.us", "dod.teams.microsoft.us"].contains(&host.as_str()) {
        begins(&["/l/meetup-join/", "/meet/", "/l/meeting/"])
    } else if host == "meet.google.com" {
        // `abc-defg-hij`
        let code = path.trim_start_matches('/').split(['/', '?', '#']).next().unwrap_or("");
        path.starts_with("/lookup/") || code.contains('-') && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
    } else if of("webex.com") {
        begins(&["/meet/", "/join/", "/m/"]) || path.contains("/j.php") || path.contains("/meet/")
    } else {
        ["meet.goto.com", "global.gotomeeting.com", "meet.jit.si", "whereby.com", "facetime.apple.com", "chime.aws"].contains(&host.as_str()) && path.len() > 1
    }
}
/// Outlook hides the addresses in invitations behind one of its own.
fn unwrapped(url: &str) -> Option<String> {
    let (host, path) = parts(url)?;
    if !host.ends_with(".safelinks.protection.outlook.com") {
        return None;
    }
    let v = path.split(['?', '&']).find_map(|p| p.strip_prefix("url="))?;
    let mut out = Vec::with_capacity(v.len());
    let mut b = v.bytes();
    while let Some(c) = b.next() {
        out.push(if c == b'%' {
            let mut digit = || (b.next()? as char).to_digit(16);
            (digit()? * 16 + digit()?) as u8
        } else {
            c
        });
    }
    let inner = String::from_utf8(out).ok()?;
    (inner.bytes().all(|b| b.is_ascii_graphic() && b != b'"' && b != b'\\') && joins(&inner)).then_some(inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_calls_are_found_in_any_text() {
        for (text, found) in [
            ("https://zoom.us/j/123456789?pwd=aBc.1", "https://zoom.us/j/123456789?pwd=aBc.1"),
            ("Join: <https://us02web.zoom.us/j/123>, or call us", "https://us02web.zoom.us/j/123"),
            ("Agenda https://example.com/a then https://meet.google.com/abc-defg-hij.", "https://meet.google.com/abc-defg-hij"),
            (
                "(https://Teams.Microsoft.com/l/meetup-join/19%3ameeting_x%40thread.v2/0?context=%7b%22Tid%22%7d)",
                "https://Teams.Microsoft.com/l/meetup-join/19%3ameeting_x%40thread.v2/0?context=%7b%22Tid%22%7d",
            ),
            ("https://teams.live.com/meet/9312?p=x", "https://teams.live.com/meet/9312?p=x"),
            ("https://acme.webex.com/acme/j.php?MTID=m1", "https://acme.webex.com/acme/j.php?MTID=m1"),
            ("https://eur01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fteams.microsoft.com%2Fl%2Fmeetup-join%2F19&data=05", "https://teams.microsoft.com/l/meetup-join/19"),
        ] {
            assert_eq!(link(text).as_deref(), Some(found), "{text}");
        }
    }
    #[test]
    fn nothing_else_is_ever_offered() {
        for text in [
            "",
            "Room 4",
            "http://zoom.us/j/1",
            "https://zoom.us/u/abc",
            "https://zoom.us/j/",
            "https://notzoom.us/j/1",
            "https://zoom.us.example.com/j/1",
            "https://meet.google.com@example.com/abc-defg-hij",
            "https://meet.google.com:8443/abc-defg-hij",
            "https://meet.google.com/",
            "https://meet.google.com/about",
            "https://teams.microsoft.com/meetingOptions/?x=1",
            "https://example.com/?u=zoom.us/j/1",
            "file:///c:/zoom.us/j/1",
            "https://eur01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fexample.com%2Fj%2F1",
            "https://eur01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fzoom.us%2Fj%2F1%22%20calc",
            "https://eur01.safelinks.protection.outlook.com/?url=%",
            "https://ünï.zoom.us/j/1",
        ] {
            assert_eq!(link(text), None, "{text}");
        }
        assert_eq!(link(&format!("https://zoom.us/j/{}", "1".repeat(5000))), None);
    }
    #[test]
    fn a_title_is_shown_without_it() {
        assert_eq!(without("Standup  https://meet.google.com/abc-defg-hij today", "https://meet.google.com/abc-defg-hij"), "Standup today");
        assert_eq!(without("https://meet.google.com/abc-defg-hij", "https://meet.google.com/abc-defg-hij"), "https://meet.google.com/abc-defg-hij");
    }
}
