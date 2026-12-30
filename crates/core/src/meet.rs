//! Finds the link to a video call in what a calendar says about an event. Anybody can send an invitation, so only the addresses of
//! known services count, and only those that lead into a call.

const LONGEST: usize = 2000;

const HTTPS: &str = "https://";

/// The first one in a text.
pub fn link(text: &str) -> Option<String> {
    let mut from = 0;
    // Each address is looked at once, or a text made of nothing but beginnings would take hours.
    while let Some(i) = text[from..].find("://") {
        let (at, sign) = ((from + i).checked_sub(5), from + i + 3);
        from = sign;
        let rest = &text[sign..];
        if !at.and_then(|a| text.get(a..sign)).is_some_and(|s| s.eq_ignore_ascii_case(HTTPS)) {
            continue;
        }
        // As much of it as can be part of an address.
        let end = rest.find(|c: char| !c.is_ascii_graphic() || matches!(c, '"' | '<' | '>' | '\\' | '^' | '`' | '{' | '|' | '}' | '\'')).unwrap_or(rest.len());
        from += end;
        if end > LONGEST {
            continue;
        }
        // Some calendars write their texts as a page for the web.
        let rest = ["&quot;", "&lt;", "&gt;"].iter().fold(&rest[..end], |r, c| r.split(c).next().unwrap_or(r)).replace("&amp;", "&");
        let url = format!("{HTTPS}{}", rest.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '*', '_']));
        if joins(&url) {
            return Some(url);
        }
        // Behind an address of somebody who looks at everything first.
        let inner = || url.rfind(HTTPS).filter(|i| *i > 0).map(|i| url[i..].split("__;").next().unwrap_or("").to_owned()).filter(|u| joins(u));
        if let Some(u) = unwrapped(&url).or_else(inner) {
            return Some(u);
        }
    }
    None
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
        begins(&["/l/meetup-join/", "/meet/", "/l/meeting/"]) || path.starts_with("/v2/") && path.contains("meetingjoin=true")
    } else if host == "meet.google.com" {
        // `abc-defg-hij`
        let code = path.trim_start_matches('/').split(['/', '?', '#']).next().unwrap_or("");
        path.starts_with("/lookup/") || code.contains('-') && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
    } else if of("webex.com") {
        begins(&["/meet/", "/join/", "/m/"]) || path.contains("/j.php") || path.contains("/meet/") || path.starts_with("/wbxmjs/joinservice/")
    } else {
        ["meet.goto.com", "global.gotomeeting.com", "meet.jit.si", "whereby.com", "facetime.apple.com", "chime.aws"].contains(&host.as_str()) && path.len() > 1
    }
}
/// Outlook hides the addresses in invitations behind one of its own, and so does Google.
fn unwrapped(url: &str) -> Option<String> {
    let (host, path) = parts(url)?;
    if !host.ends_with(".safelinks.protection.outlook.com") && !(host == "www.google.com" && path.starts_with("/url?")) {
        return None;
    }
    let v = path.split(['?', '&']).find_map(|p| p.strip_prefix("url=").or(p.strip_prefix("q=")))?;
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
            ("<a href=\"https://zoom.us/j/1?pwd=a&amp;from=b\">", "https://zoom.us/j/1?pwd=a&from=b"),
            ("&lt;a href=&quot;https://zoom.us/j/1&quot;&gt;", "https://zoom.us/j/1"),
            ("HTTPS://Zoom.us/j/5", "https://Zoom.us/j/5"),
            ("https://www.google.com/url?q=https%3A%2F%2Fmeet.google.com%2Fabc-defg-hij&sa=D", "https://meet.google.com/abc-defg-hij"),
            ("https://urldefense.com/v3/__https://zoom.us/j/99__;!!x$", "https://zoom.us/j/99"),
            ("https://acme.webex.com/wbxmjs/joinservice/sites/acme/meeting/download/abc", "https://acme.webex.com/wbxmjs/joinservice/sites/acme/meeting/download/abc"),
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
            "://zoom.us/j/1",
            "ünhttp://zoom.us/j/1",
            "https://www.google.com/url?q=https%3A%2F%2Fexample.com%2Fj%2F1",
            "https://www.google.com.example.com/url?q=https%3A%2F%2Fzoom.us%2Fj%2F1",
        ] {
            assert_eq!(link(text), None, "{text}");
        }
        assert_eq!(link(&format!("https://zoom.us/j/{}", "1".repeat(5000))), None);
    }
    #[test]
    fn a_text_made_to_take_long_does_not() {
        // A text four times as long takes about four times as long, on a busy computer too, and not sixteen times.
        let quickest = |text: &str| {
            let once = || {
                let t = std::time::Instant::now();
                assert_eq!(link(text), None);
                t.elapsed()
            };
            (0..3).map(|_| once()).min().unwrap()
        };
        for part in ["https://".to_owned(), "https".to_owned(), "://".to_owned(), format!("{} ", "https://".repeat(240)), "https://a?url=%68 ".to_owned()] {
            let text = part.repeat((1 << 20) / part.len());
            let short = quickest(&part.repeat((1 << 18) / part.len()));
            let long = quickest(&text);
            assert!(long < short * 9 + std::time::Duration::from_millis(50), "{part:.12}: {short:?} and {long:?}");
            assert_eq!(link(&format!("{text} https://zoom.us/j/1")).as_deref(), Some("https://zoom.us/j/1"));
        }
    }
    #[test]
    fn a_title_is_shown_without_it() {
        assert_eq!(without("Standup  https://meet.google.com/abc-defg-hij today", "https://meet.google.com/abc-defg-hij"), "Standup today");
        assert_eq!(without("https://meet.google.com/abc-defg-hij", "https://meet.google.com/abc-defg-hij"), "https://meet.google.com/abc-defg-hij");
    }
}
