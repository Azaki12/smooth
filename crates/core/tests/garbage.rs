//! Every parser gets damaged versions of what it expects. None may panic or run for long: what
//! they read comes from the network, from other programs and from people.
use smooth_core::date::Date;
use smooth_core::*;

/// Small and repeatable (xorshift).
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

fn damage(seed: &str, d: &mut Dice) -> String {
    const BITS: &[&str] = &["€", "ż", "😀", "\u{0}", "\u{301}", "-", "9999999999999999999", "\"", ":", ";", "=", ",", "\n", "", " ", "0", "{", "[", "(", "^", "e", "."];
    let mut c: Vec<char> = seed.chars().collect();
    for _ in 0..1 + d.roll(4) {
        let at = d.roll(c.len() + 1);
        match d.roll(4) {
            0 => c.truncate(at),
            1 if at < c.len() => drop(c.remove(at)),
            2 if at < c.len() => {
                let to = (at + d.roll(12)).min(c.len());
                let piece: Vec<char> = c[at..to].to_vec();
                c.splice(at..at, piece);
            }
            _ => drop(c.splice(at..at, BITS[d.roll(BITS.len())].chars())),
        }
    }
    c.into_iter().collect()
}

fn feed(seeds: &[&str], mut f: impl FnMut(&str)) {
    let mut d = Dice(0x9E37_79B9_7F4A_7C15);
    for s in seeds {
        f(s);
        for _ in 0..4000 {
            f(&damage(s, &mut d));
        }
    }
}

#[test]
fn calendars() {
    let (from, to) = (Date::new(2026, 12, 1), Date::new(2027, 2, 1));
    feed(
        &[
            "BEGIN:VEVENT\nUID:a\nSUMMARY:Stand\\, up\nDTSTART;TZID=Europe/Warsaw:20261130T093000\nDTEND:20261130T100000Z\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,-1FR;UNTIL=20270101\nEXDATE:20261225T093000\nEND:VEVENT",
            "BEGIN:VEVENT\nSUMMARY:x\nDTSTART;VALUE=DATE:19900315\nDURATION:P1DT2H\nRRULE:FREQ=MONTHLY;COUNT=400;BYDAY=2TU\nRECURRENCE-ID:20261223T093000\nEND:VEVENT",
            "BEGIN:VEVENT\nDTSTART:20260101\nRRULE:FREQ=DAILY\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART:20240229\nRRULE:FREQ=YEARLY\nEND:VEVENT",
            "BEGIN:VCALENDAR\nBEGIN:VTIMEZONE\nTZID:A\nBEGIN:STANDARD\nDTSTART:16010101T020000\nTZOFFSETFROM:-0400\nTZOFFSETTO:-0500\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU\nEND:STANDARD\nBEGIN:DAYLIGHT\nDTSTART:19700308T020000\nTZOFFSETFROM:-0500\nTZOFFSETTO:-0400\nRDATE:20260308T020000\nEND:DAYLIGHT\nEND:VTIMEZONE\nBEGIN:VEVENT\nDTSTART;TZID=\"A\":20261130T093000\nRRULE:FREQ=WEEKLY;UNTIL=20270101T000000Z\nEND:VEVENT",
        ],
        |t| drop(ics::events(t, from, to, &|x| x + 3600)),
    );
}

#[test]
fn network_answers() {
    feed(&[r#"{"results":[{"name":"London","latitude":51.5,"longitude":-0.1,"country":"UK","admin1":"England"}]}"#], |t| drop(feeds::towns(t, |z| Some(z.into()))));
    feed(
        &[
            r#"{"current":{"temperature_2m":1.5,"apparent_temperature":-2,"relative_humidity_2m":80,"wind_speed_10m":12,"weather_code":3,"is_day":1},"hourly":{"time":["2026-12-24T00:00"],"temperature_2m":[1],"weather_code":[61],"precipitation_probability":[40]},"daily":{"time":["2026-12-24"],"temperature_2m_min":[0],"temperature_2m_max":[4],"weather_code":[0]}}"#,
        ],
        |t| drop(feeds::weather(t)),
    );
    feed(&[r#"<td data-date="2026-12-24" id="c-1" data-level="2"></td><tool-tip for="c-1">13 contributions on December 24th.</tool-tip>"#], |t| drop(feeds::contributions(t)));
    feed(&["\"libraryfolders\"\n{\n \"0\"\n {\n  \"path\"\t\t\"C:\\\\Games\"\n }\n}"], |t| assert!(feeds::vdf(t, "path").len() < 100));
}

#[test]
fn releases() {
    feed(
        &[
            r##"{"tag_name":"v0.3.0","html_url":"https://github.com/Azaki12/smooth/releases/tag/v0.3.0","body":"Hi\n## New\n- **a** [b](c) `d`\n  e","assets":[{"name":"smooth.exe","size":3000000,"digest":"sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","url":"https://api.github.com/repos/Azaki12/smooth/releases/assets/1","browser_download_url":"https://github.com/Azaki12/smooth/releases/download/v0.3.0/smooth.exe"}]}"##,
        ],
        |t| drop(release::read(t)),
    );
}

#[test]
fn plan_limits() {
    let look = |p: usage::Plan| {
        for w in &p.windows {
            let _ = (w.current(1_782_290_000), w.runs_out(1_782_290_000), w.gone(1_782_290_000));
        }
        let _ = p.main(Default::default(), 1_782_290_000);
    };
    feed(&[r#"{"rate_limits":{"five_hour":{"used_percentage":58.2,"resets_at":1782300000},"seven_day":{"used_percentage":34,"resets_at":1782900000}},"model":{"display_name":"x"}}"#], |t| {
        usage::claude(t, 1_782_290_000).into_iter().for_each(look)
    });
    feed(&[r#"{"version":2,"samples":[{"t":1782280000000,"org":"x","u":{"fh":9,"sd":28}},{"t":1782289000000,"org":"x","u":{"fh":12,"sd":28}}]}"#], |t| {
        usage::claude_app(t, 1_782_290_000).into_iter().for_each(look)
    });
    feed(
        &[
            r#"{"displayName":"Work","driver":"cursor","instanceId":"cursor_work","enabled":true,"usageLimits":{"checkedAt":"2026-12-24T21:05:33.309Z","windows":[{"label":"Overall","usedPercent":66.6,"resetsAt":"2027-01-16T12:10:54.000Z","windowDurationMins":44640}],"resetCredits":{"availableCount":1}}}"#,
            r#"[{"name":"Budget","windows":[{"label":"Tokens","used":40,"of":200,"resets_at":"2027-02-01T00:00:00+02:00","minutes":43200}]}]"#,
        ],
        |t| usage::own(t, "file", 0).into_iter().for_each(look),
    );
    feed(&[r#"<toast><visual><image placement="appLogoOverride" hint-crop="circle" src="file:///C%3A/a%C4%85.png"/></visual></toast>"#], |t| drop(smooth_core::toast::face(t)));
    feed(&[r#"<toast activationType="protocol" launch="ms-settings:a&amp;b"><visual/></toast>"#], |t| drop(smooth_core::toast::link(t)));
    feed(
        &[
            r#"{"timestamp":"2026-12-24T10:00:00Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":81.0,"window_minutes":300,"resets_at":1782300000},"secondary":{"used_percent":61.0,"window_minutes":10080,"resets_in_seconds":4000},"plan_type":"plus"}}}"#,
        ],
        |t| drop(usage::codex(t, 0)),
    );
}

#[test]
fn typed_text() {
    let today = Date::new(2026, 12, 24);
    feed(
        &[
            "Dentist at 3 pm tomorrow",
            "Dentysta jutro o 15:30",
            "Obiad w czwartek 12.00",
            "1h 30m",
            "Sync 10-11am 31/12",
            "In 3 days tonight at 8 – 9 pm",
            "Exam on the 3rd quarter past 3 next fri",
            "3日後の今夜8時",
        ],
        |t| {
            let _ = (quickadd::parse(t, today, today), quickadd::duration(t));
        },
    );
    feed(&["2*(3+4)^2/sqrt(2)", "15% of 80", "-2^-3^2", "1,234.5+1,00,000"], |t| drop((calc::eval(t, false).map(|v| calc::show(v, false)), calc::eval(t, true).map(|v| calc::show(v, true)))));
    feed(&["Your code is 482 913", "Kod: 4829-13, ważny 5 minut", "G-482913 is your verification code"], |t| drop(codes::find(t)));
    feed(&["yt lo fi", "github.com/x?a=b", "wiki Łódź"], |t| {
        let _ = (search::score(t, "Visual Studio Code"), search::score("code", t), search::shortcut(t), search::as_url(t), search::encode(t));
    });
    let text = config::Config::default().text();
    feed(&[&text], |t| {
        let c = config::Config::parse(t);
        assert!(c.bar.order.contains(&config::Island::Apps) && (0.3..=0.95).contains(&c.look.tint));
    });
}

#[test]
fn text_fields() {
    use edit::{Move, TextBox};
    let mut d = Dice(7);
    let mut t = TextBox::new("zażółć 😀 gęślą\u{301} jaźń");
    for _ in 0..20_000 {
        let m = [Move::Left, Move::Right, Move::WordLeft, Move::WordRight, Move::Start, Move::End][d.roll(6)];
        match d.roll(6) {
            0 => t.insert(["a", "", "😀\u{301}", "x y\nz", "ż"][d.roll(5)]),
            1 => t.delete(m),
            2 => t.place(d.roll(60), d.roll(2) == 0),
            3 => t.select_all(),
            _ => t.go(m, d.roll(2) == 0),
        }
        let (a, b) = t.selection();
        assert!(a <= b && b <= t.len());
        let _ = (t.selected(), t.before(b));
    }
}

#[test]
fn styled_texts() {
    let page = "<html><head><style>p.A, a:link {color:#123456; font:bold 11pt \"X Y\"} @media print {p {x:y}}</style></head><body><!--StartFragment--><p class=A>One &amp; <b>two<br></b></p><ul><li>x</li></ul><table bgcolor=red><tr><td>a<td><img width=6 src='data:image/png;base64,iVBORw0KGgo='></table><!--EndFragment--></body></html>";
    let clip = String::from_utf8(markup::to_clip(page)).unwrap();
    feed(&[page], |t| {
        if let Some(mut r) = rich::Rich::read(t, |_| None) {
            let n = r.text().chars().count();
            let _ = r.html();
            r.replace(n / 3, n / 2, "x\ny");
            r.change(0, n / 2, &rich::Change::Under(false));
            let mut other = r.part(1, n);
            other.put(n / 2, &r);
            other.undress(0, n);
            other.replace(0, n * 9, "");
        }
    });
    feed(&[&clip], |t| drop(markup::from_clip(t.as_bytes())));
}

/// Pages that nobody wrote. What goes out of them is always something that may go out, and reading that again changes nothing much.
#[test]
fn pages_of_any_kind() {
    const NAMES: &[&str] = &[
        "p", "div", "span", "b", "a", "img", "table", "tr", "td", "li", "ul", "ol", "br", "font", "script", "style", "iframe", "svg", "textarea", "title", "image", "frame", "v:shape", "o:p", "pre",
        "body", "b<script", "a\"", "bgsound",
    ];
    const KEYS: &[&str] = &["href", "src", "style", "onclick", "class", "width", "title", "srcdoc", "\"", "'", "<", "a=b", "HREF", "start", "type", "color", "face", "hidden", "dir", "alt"];
    const VALUES: &[&str] = &[
        "javascript:alert(1)",
        "java\nscript:x",
        "&#106;avascript:x",
        "data:text/html,x",
        "file://server/x.png",
        "\\\\server\\x.png",
        "https://a.b/c",
        "\"><script>x</script>",
        "&lt;script&gt;",
        "color:red;background:url(file://s/x)",
        "background:u\\72l(x)",
        "font-family:symbol",
        "font-family:\"a&quot;b\"",
        "white-space:pre",
        "kept:0",
        "data:image/png;base64,iVBORw0KGgo=",
        "1",
        "",
        "--></style><script>",
        "MsoNormal",
        "rtl",
        "text-transform:uppercase",
        "mso-tab-count:3",
    ];
    const TEXTS: &[&str] = &[
        "x",
        " ",
        "\n",
        "&lt;script&gt;",
        "&#0;",
        "<",
        ">",
        "&",
        "\"",
        "<!--",
        "-->",
        "<!--StartFragment-->",
        "<!--EndFragment-->",
        "</",
        "</é",
        "<?",
        "é",
        "\u{a0}",
        "\u{fffc}",
        "p{color:red}",
        "/*",
        "{",
        "}",
        "@media{",
        "\0",
        "\r\n",
        "\t",
        "😀",
    ];
    let mut d = Dice(0x5EED_1234_9876_0001);
    for _ in 0..1500 {
        let mut page = String::new();
        for _ in 0..1 + d.roll(30) {
            let of = |d: &mut Dice, v: &[&str]| v[d.roll(v.len())].to_string();
            match d.roll(5) {
                0 | 1 => {
                    page += &format!("<{}", of(&mut d, NAMES));
                    for _ in 0..d.roll(4) {
                        let quote = of(&mut d, &["\"", "'", ""]);
                        page += &format!(" {}={quote}{}{}", of(&mut d, KEYS), of(&mut d, VALUES), if d.roll(12) == 0 { "" } else { &quote });
                    }
                    page += &of(&mut d, &[">", ">", ">", "/>", ""]);
                }
                2 => page += &format!("</{}>", of(&mut d, NAMES)),
                _ => page += &of(&mut d, TEXTS),
            }
        }
        let Some(r) = rich::Rich::read(&page, |_| None) else { continue };
        let html = r.html().to_lowercase();
        // Inside of tags every second piece between quotes is a value. Anywhere else anything may be there as a text.
        for tag in html.split('<').skip(1) {
            let name = tag.split([' ', '>']).next().unwrap();
            assert!(!["script", "style", "iframe", "svg", "frame", "textarea", "title"].contains(&name), "{name} in {html} of {page:?}");
            let pieces: Vec<&str> = tag.split('"').collect();
            for v in pieces.as_chunks::<2>().0.iter().take_while(|v| !v[0].contains('>')) {
                let key = v[0].trim_end_matches('=').rsplit(' ').next().unwrap();
                let bad: &[&str] = match key {
                    "href" => &["javascript", "data:"],
                    "src" => &["file", "\\", "kept"],
                    _ => &[],
                };
                let inside = key == "style" && (v[1].contains("url(") || v[1].contains('\\'));
                assert!(!key.starts_with("on") && key != "srcdoc" && !inside && (name != "a" && name != "img" || !bad.iter().any(|b| v[1].trim().starts_with(b))), "{v:?} in {html} of {page:?}");
            }
        }
        let again = rich::Rich::read(&r.html(), |_| None).map(|r| r.text()).unwrap_or_default();
        assert_eq!(again, r.text(), "{page:?}\n{}", r.html());
        assert_eq!(rich::Rich::unpack(&r.pack()).map(|r| r.text()), Some(r.text()), "{page:?}\n{}", r.html());
    }
}
