//! "Dentist tomorrow 3pm" / "Dentysta jutro 15:30" → a title, a day and maybe a time. The words come from the files of the
//! languages, see `Words`.
use crate::date::Date;
use crate::i18n::{locales, month_first, words, Locale, Words};

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub title: String,
    pub day: Date,
    /// Minutes after midnight. `None` means a thing to do, not an appointment.
    pub minutes: Option<i64>,
}

type Say<'a> = &'a [&'static Words];
type Of = fn(&Words) -> &Vec<&'static str>;

fn has(say: Say, of: Of, word: &str) -> bool {
    say.iter().any(|w| of(w).contains(&word))
}
/// How many of the words from `at` on are one of these phrases, the longest one counts.
fn phrase(say: Say, of: Of, low: &[String], at: usize) -> Option<usize> {
    let fits = |p: &str| {
        let n = p.split(' ').count();
        (at + n <= low.len() && p.split(' ').zip(&low[at..]).all(|(p, l)| means(say, l, p))).then_some(n)
    };
    say.iter().flat_map(|w| of(w)).filter_map(|p| fits(p)).max()
}
/// The word itself, or with something short that the language puts behind it.
fn means(say: Say, written: &str, word: &str) -> bool {
    written.strip_prefix(word).is_some_and(|end| end.is_empty() || has(say, |w| &w.particles, end))
}
/// How many of the last words are one of these phrases.
fn ends_with(say: Say, of: Of, low: &[String]) -> usize {
    let fits = |p: &str| {
        let n = p.split(' ').count();
        (n <= low.len() && p.split(' ').eq(low[low.len() - n..].iter().map(String::as_str))).then_some(n)
    };
    say.iter().flat_map(|w| of(w)).filter_map(|p| fits(p)).max().unwrap_or(0)
}

/// `15:30`, `3pm`, `15h30`, `下午3点半`.
struct Time {
    h: i64,
    m: Option<i64>,
    pm: Option<bool>,
    /// Said to be a time by more than its digits.
    sure: bool,
    /// Written like a price.
    dotted: bool,
    /// What follows the hour is a word for it, so minutes may still come.
    open: bool,
}
impl Time {
    fn read(say: Say, tok: &str) -> Option<Time> {
        // Some languages put an ending behind it: 15:30'da.
        let tok = tok.split_once(['\'', '’']).filter(|t| !t.1.is_empty() && t.1.chars().all(char::is_alphabetic)).map_or(tok, |t| t.0);
        // "@3pm"
        let tok = tok.strip_prefix('@').unwrap_or(tok);
        let tok = say.iter().flat_map(|w| &w.particles).filter_map(|p| tok.strip_suffix(p)).min_by_key(|t| t.len()).unwrap_or(tok);
        let cut = |of: Of| say.iter().flat_map(|w| of(w)).find_map(|p| tok.strip_suffix(p).or_else(|| tok.strip_prefix(p)));
        let (body, pm) = match (cut(|w| &w.pm), cut(|w| &w.am)) {
            (Some(t), _) => (t.trim(), Some(true)),
            (_, Some(t)) => (t.trim(), Some(false)),
            _ => (tok, None),
        };
        let digits = body.bytes().take_while(u8::is_ascii_digit).count();
        let (h, rest) = body.split_at(digits);
        let mut t = Time { h: h.parse().ok().filter(|_| digits <= 2)?, m: None, pm, sure: pm.is_some(), dotted: false, open: false };
        if rest.is_empty() {
            return Some(t);
        }
        t.sure = true;
        if let Some(m) = rest.strip_prefix([':', '.']) {
            t.m = Some(m.parse().ok().filter(|_| m.len() == 2)?);
            t.dotted = rest.starts_with('.') && pm.is_none();
            return Some(t);
        }
        let m = say.iter().flat_map(|w| &w.clock).filter_map(|c| rest.strip_prefix(c)).min_by_key(|m| m.len())?;
        t.open = m.is_empty();
        t.m = if m.is_empty() { None } else { Some(minutes(say, m)?) };
        Some(t)
    }
    fn minutes(&self) -> Option<i64> {
        let h = match self.pm {
            Some(p) if self.h <= 12 => self.h % 12 + if p { 12 } else { 0 },
            Some(false) => return None,
            _ => self.h,
        };
        let m = self.m.unwrap_or(0);
        (h < 24 && m < 60).then_some(h * 60 + m)
    }
}
/// The part after the hour: `30`, `30分`, or half of it.
fn minutes(say: Say, m: &str) -> Option<i64> {
    if ["半", "반"].contains(&m) {
        return Some(30);
    }
    let n = m.bytes().take_while(u8::is_ascii_digit).count();
    ((1..=2).contains(&n) && (n == 2 && m.len() == 2 || has(say, |w| &w.minutes, &m[n..]))).then(|| m[..n].parse().ok())?
}

/// A time that begins at this word: minutes after midnight, how many words it takes, whether it could be a price, and whether it says
/// which half of the day.
fn time_at(say: Say, low: &[String], at: usize) -> Option<(i64, usize, bool, bool)> {
    // The part of the day and how many words it takes: "pm", "de la tarde".
    let half = |i: usize| {
        let pm = phrase(say, |w| &w.pm, low, i).map(|n| (true, n));
        pm.or_else(|| Some((false, phrase(say, |w| &w.am, low, i)?)))
    };
    let mut i = at;
    let before = half(at);
    i += before.map_or(0, |h| h.1);
    let mut t = Time::read(say, low.get(i)?)?;
    i += 1;
    if low.get(i).is_some_and(|w| say.iter().flat_map(|s| &s.clock).any(|c| means(say, w, c))) {
        // "15 Uhr", or "15.30 Uhr"
        (t.sure, t.open, t.dotted) = (true, t.m.is_none(), false);
        i += 1;
    }
    if t.open {
        if let Some(m) = low.get(i).and_then(|m| minutes(say, m)) {
            t.m = Some(m);
            i += 1;
        }
    }
    // "الساعة ٣ ونصف": a word of its own for the half or the quarter behind it.
    let part = low.get(i).filter(|_| t.m.is_none()).and_then(|w| [("ونصف", 30), ("وربع", 15)].into_iter().find(|p| p.0 == w));
    if let Some((_, m)) = part {
        (t.m, t.sure) = (Some(m), true);
        i += 1;
    }
    let after = half(i).filter(|_| before.is_none() && t.pm.is_none());
    i += after.map_or(0, |h| h.1);
    t.pm = t.pm.or(before.or(after).map(|h| h.0));
    t.dotted &= t.pm.is_none();
    (t.sure || t.pm.is_some()).then_some(())?;
    Some((t.minutes()?, i - at, t.dotted, t.pm.is_some()))
}
/// An hour with nothing that says so: `9`. Who goes to the dentist at 3 goes in the afternoon.
fn bare_hour(tok: &str) -> Option<i64> {
    let h: i64 = tok.parse().ok().filter(|_| tok.len() <= 2 && tok.bytes().all(|c| c.is_ascii_digit()))?;
    (h < 24).then_some(if (1..=6).contains(&h) { h + 12 } else { h } * 60)
}
/// "quarter past 3", "half past 9 am". Only English has so few ways to say it.
fn past_at(say: Say, low: &[String], at: usize) -> Option<(i64, usize)> {
    let english = crate::i18n::find("en")?.words();
    say.iter().any(|w| std::ptr::eq(*w, english)).then_some(())?;
    let word = |i: usize| low.get(at + i).map(String::as_str);
    let m = match (word(0)?, word(1)?) {
        ("quarter", "past") => 15,
        ("half", "past") => 30,
        ("quarter", "to") => -15,
        _ => return None,
    };
    if let Some((h, n, ..)) = time_at(say, low, at + 2).filter(|t| t.3 && t.0 % 60 == 0) {
        return Some(((h + m).rem_euclid(1440), n + 2));
    }
    Some((bare_hour(word(2)?).filter(|h| (1..=18 * 60).contains(h))? + m, 3))
}
/// "14:00-15:00", "10-11am", "from 2 to 3pm": when it begins, how many words it takes, and what it says.
fn from_to(say: Say, toks: &[&str], low: &[String], at: usize) -> Option<(i64, usize, String)> {
    const DASHES: [char; 3] = ['-', '–', '—'];
    let written = |from: usize, n: usize| toks[from..from + n].join(" ").trim_matches([',', ';']).to_string();
    // Of an hour alone the end says which half of the day it is in.
    let begin = |hour: &str, end: (i64, usize, bool, bool)| {
        let h = hour.parse::<i64>().ok().filter(|h| *h < 24 && hour.len() <= 2)? * 60;
        let later = Some(h + 720).filter(|l| end.3 && h < 720 && *l < end.0);
        Some(later.unwrap_or(h % if end.3 && h == 720 && end.0 < 720 { 720 } else { 1440 }))
    };
    if let Some((a, b)) = low[at].split_once(DASHES) {
        let rest: Vec<String> = std::iter::once(b.to_string()).chain(low[at + 1..].iter().cloned()).collect();
        let end = time_at(say, &rest, 0).filter(|t| !t.2)?;
        let t = Time::read(say, a)?;
        let start = if t.sure { t.minutes()? } else { begin(a, end)? };
        let (x, y) = toks[at].split_once(DASHES)?;
        let more = if end.1 > 1 { format!(" {}", written(at + 1, end.1 - 1)) } else { String::new() };
        return Some((start, end.1, format!("{x}–{}{more}", y.trim_matches([',', ';']))));
    }
    let first = time_at(say, low, at);
    let n = first.map_or(1, |t| t.1);
    let next = low.get(at + n)?;
    let dash = first.is_some() && next.chars().count() == 1 && next.starts_with(DASHES);
    let sep = if dash { 1 } else { phrase(say, |w| &w.until, low, at + n)? };
    let end = time_at(say, low, at + n + sep).filter(|t| !t.2)?;
    let start = match first {
        Some(t) => t.0,
        None => begin(&low[at], end)?,
    };
    Some((start, n + sep + end.1, format!("{}–{}", written(at, n), written(at + n + sep, end.1))))
}

/// What stands before a name or a thing, so what follows is no day: "the sun", "à la mer", "avec Sam".
const BEFORE_THINGS: [&str; 24] = ["the", "a", "an", "to", "with", "and", "la", "les", "un", "une", "avec", "et", "chez", "mit", "und", "zu", "con", "una", "al", "com", "um", "z", "ze", "i"];

/// A short form is a day after a joiner ("on sat", "w pt"), or when it is not the first word and nothing but a time follows
/// it ("Dentist sat 3pm"). Without a time that goes only for the language of the user, not for that of another keyboard.
fn means_day(say: Say, toks: &[&str], low: &[String], at: usize, n: usize) -> bool {
    let capital = toks[at].starts_with(char::is_uppercase);
    let name = match low[at].as_str() {
        // In German a day has a capital letter, and "do" has none.
        "do" | "so" | "mi" | "di" => !capital && has(say, |w| &w.days[0], "montag"),
        // In French it has none, and a man called Sam has one.
        "sam" => capital,
        _ => false,
    };
    let joined = ends_with(say, |w| &w.joiners, &low[..at]) > 0;
    if name || at == 0 || !joined && BEFORE_THINGS.contains(&low[at - 1].as_str()) {
        return joined && !name;
    }
    let rest = at + n;
    let timed = || time_at(say, low, rest).is_some_and(|t| rest + t.1 == low.len());
    let common = ["sam", "mer", "mar", "jeu", "do", "so"].contains(&low[at].as_str());
    joined || timed() || rest == low.len() && !common && say.first().is_some_and(|w| w.short.contains(&low[at].as_str()))
}

/// The number of a day of the month: `5`, `5.`, `5th`, `5日`.
fn day_number(tok: &str) -> Option<u8> {
    let n = tok.bytes().take_while(u8::is_ascii_digit).count();
    let end = &tok[n..];
    let fits = (1..=2).contains(&n) && ["", ".", "st", "nd", "rd", "th", "er", "º", "ª", "日", "号", "號", "일"].contains(&end);
    tok[..n].parse().ok().filter(|d| fits && (1..=31).contains(d))
}
fn month(say: Say, tok: &str) -> Option<u8> {
    let tok = tok.trim_end_matches('.');
    // English ones are often cut short: "5 Jan", "3 Sept".
    let english = crate::i18n::find("en").map(|l| l.words());
    let cut = |w: &Words, m: &str| tok.len() >= 3 && english.is_some_and(|e| std::ptr::eq(e, w)) && m.starts_with(tok);
    let at = |w: &&'static Words| w.months.iter().position(|names| names.iter().any(|m| !m.contains(' ') && (m.to_lowercase() == tok || cut(w, &m.to_lowercase()))));
    say.iter().find_map(at).map(|m| m as u8 + 1)
}
fn year(tok: &str) -> Option<i32> {
    tok.parse().ok().filter(|y| tok.len() == 4 && (1900..=2200).contains(y))
}
/// A written date that begins at this word, and how many words it takes: "5 January", "January 5th 2027", "5 de enero",
/// "2027-01-05". Without a year it is the next such day.
fn date_at(say: Say, low: &[String], at: usize, today: Date) -> Option<(Date, usize)> {
    let word = |i: usize| low.get(at + i).map(String::as_str);
    let first = word(0)?;
    if first.len() == 10 && first.is_ascii() && first.as_bytes()[4] == b'-' {
        return Date::parse(first).map(|d| (d, 1));
    }
    // `3月12日` is one word.
    let whole = || {
        let after = |name: &&str| first.strip_prefix(name).filter(|d| d.len() > 2).and_then(day_number);
        say.iter().find_map(|w| w.months.iter().enumerate().find_map(|(m, names)| Some((names.iter().find_map(after)?, m as u8 + 1))))
    };
    let of = matches!(word(1), Some("of" | "de" | "di")) as usize;
    // In Vietnamese it is "12 tháng 3".
    let two = |i: usize| {
        let name = format!("{} {}", word(i)?, word(i + 1)?.trim_end_matches('.'));
        say.iter().find_map(|w| w.months.iter().position(|names| names.iter().any(|m| m.to_lowercase() == name))).map(|m| m as u8 + 1)
    };
    let (d, m, mut n) = match (day_number(first), month(say, first)) {
        (Some(d), _) => match month(say, word(1 + of)?) {
            Some(m) => (d, m, 2 + of),
            None => (d, two(1)?, 3),
        },
        // The name alone could be a word: "May 5" is a day, "may 5pm" is not.
        (_, Some(m)) => (day_number(word(1)?)?, m, 2),
        _ => {
            let (d, m) = whole()?;
            (d, m, 1)
        }
    };
    let said = word(n).and_then(year);
    n += said.is_some() as usize;
    let on = |y: i32| Some(Date::new(y, m, d)).filter(|x| x.d <= x.month_len());
    let day = match said {
        Some(y) => on(y)?,
        None => (today.y..today.y + 9).filter_map(on).find(|x| *x >= today)?,
    };
    Some((day, n))
}
/// `31/12`, `5/1/2027`, `31.12.`: the day it means, and whether it can hardly be anything else.
fn numbers(tok: &str, today: Date, month_first: bool) -> Option<(Date, bool)> {
    let sep = tok.chars().find(|c| matches!(c, '/' | '.' | '-'))?;
    let ended = sep == '.' && tok.ends_with('.');
    let parts: Vec<&str> = tok.strip_suffix('.').filter(|_| ended).unwrap_or(tok).split(sep).collect();
    let n = parts.iter().map(|p| p.parse::<i32>().ok().filter(|_| p.bytes().all(|c| c.is_ascii_digit()))).collect::<Option<Vec<_>>>()?;
    let short = |i: usize| parts[i].len() <= 2;
    let (a, b, y) = match n[..] {
        [a, b] if short(0) && short(1) && (sep == '/' || ended) => (a, b, None),
        [y, m, d] if parts[0].len() == 4 && short(1) && short(2) => {
            return Some((Some(Date::new(y, m as u8, d as u8)).filter(|x| (1..=12).contains(&m) && (1..=x.month_len() as i32).contains(&d))?, true))
        }
        [a, b, y] if short(0) && short(1) && parts[2].len() == 4 => (a, b, Some(y)),
        [a, b, y] if short(0) && short(1) && short(2) && sep != '-' => (a, b, Some(2000 + y)),
        _ => return None,
    };
    let (d, m) = match (a > 12, b > 12) {
        (true, true) => return None,
        (true, _) => (a, b),
        (_, true) => (b, a),
        _ if month_first && sep == '/' => (b, a),
        _ => (a, b),
    };
    // Around the clock.
    if (1..=31).contains(&d) && (1..=12).contains(&m) && (sep, a, b, y) != ('/', 24, 7, None) {
        let on = |y: i32| Some(Date::new(y, m as u8, d as u8)).filter(|x| x.d <= x.month_len());
        let day = match y {
            Some(y) => on(y)?,
            None => (today.y..today.y + 9).filter_map(on).find(|x| *x >= today)?,
        };
        return Some((day, y.is_some()));
    }
    None
}
/// The next day of a month with that number, today included.
fn next_with(number: u8, today: Date) -> Option<Date> {
    (0..62).map(|n| today.add(n)).find(|d| d.d == number)
}
/// "in 3 days", "3 gün sonra", "3日後": how many days, and how many words it takes.
fn ahead_at(say: Say, low: &[String], at: usize) -> Option<(i64, usize)> {
    let front = phrase(say, |w| &w.ahead, low, at);
    let from = at + front.unwrap_or(0);
    if let (Some(_), Some(word)) = (front, low.get(from)) {
        let whole = say.iter().flat_map(|w| &w.spans).filter_map(|s| s.split_once(' ')).find(|s| s.1 == word);
        if let Some(n) = whole.and_then(|s| s.0.parse().ok()) {
            return Some((n, from + 1 - at));
        }
    }
    let (number, rest) = low.get(from).map(|w| w.split_at(w.bytes().take_while(u8::is_ascii_digit).count()))?;
    let (n, rest) = if number.is_empty() { (has(say, |w| &w.one, rest).then_some(1)?, "") } else { (number.parse::<i64>().ok()?, rest) };
    let (unit, mut i) = if rest.is_empty() { (low.get(from + 1)?.as_str(), from + 2) } else { (rest, from + 1) };
    let units: [(Of, i64); 2] = [(|w| &w.day_units, 1), (|w| &w.week_units, 7)];
    let (days, behind) = units.iter().find_map(|(of, k)| {
        let after = say.iter().flat_map(|w| of(w)).filter_map(|u| unit.strip_prefix(u)).find(|r| r.is_empty() || has(say, |w| &w.later, r))?;
        Some((n * k, !after.is_empty()))
    })?;
    if !behind {
        let later = phrase(say, |w| &w.later, low, i);
        if front.is_none() {
            later?;
        }
        i += later.unwrap_or(0);
    }
    (1..=731).contains(&days).then_some((days, i - at))
}
/// A day that begins at this word, and how many words it takes.
fn day_at(say: Say, toks: &[&str], low: &[String], at: usize, today: Date) -> Option<(Date, usize)> {
    let near: [(Of, i64); 3] = [(|w| &w.today, 0), (|w| &w.tomorrow, 1), (|w| &w.after_tomorrow, 2)];
    let near = near.into_iter().filter_map(|(of, days)| Some((today.add(days), phrase(say, of, low, at)?)));
    let days: [Of; 7] = [|w| &w.days[0], |w| &w.days[1], |w| &w.days[2], |w| &w.days[3], |w| &w.days[4], |w| &w.days[5], |w| &w.days[6]];
    let (next, this) = (phrase(say, |w| &w.next, low, at), phrase(say, |w| &w.this, low, at));
    let front = next.or(this).unwrap_or(0);
    let at = at + front;
    let named = days.into_iter().enumerate().filter_map(|(wd, of)| {
        let n = phrase(say, of, low, at)?;
        if front == 0 && has(say, |w| &w.short, &low[at]) && !means_day(say, toks, low, at, n) {
            return None;
        }
        let coming = phrase(say, |w| &w.coming, low, at + n);
        let (now, wd) = (today.weekday() as i64, wd as i64);
        let ahead = match (wd - now).rem_euclid(7) {
            // Not the one at the end of this week: "next Friday" on a Thursday is not tomorrow.
            _ if next.or(coming).is_some() => 7 - now + wd,
            0 if this.is_none() => 7,
            n => n,
        };
        Some((today.add(ahead), front + n + coming.unwrap_or(0)))
    });
    let ahead = ahead_at(say, low, at - front).map(|(n, words)| (today.add(n), words));
    near.chain(ahead).chain(named).max_by_key(|d| d.1)
}

/// Puts spaces behind a day and a time that some languages write together with the rest: `明日の15時に歯医者`, `明天下午3点看牙医`.
/// Only at the beginning, or it would find some inside of words.
fn apart(w: &'static Words, part: &str) -> String {
    let mut out = String::new();
    let mut rest = part;
    let half = |t: &str| w.am.iter().chain(&w.pm).filter(|h| t.starts_with(**h)).map(|h| h.len()).max();
    loop {
        let days = [&w.today, &w.tomorrow, &w.after_tomorrow, &w.tonight].into_iter().chain(&w.days).flatten();
        let day = days.filter(|d| rest.starts_with(**d)).map(|d| d.len()).max();
        // `3日後`
        let ahead = || {
            let n = rest.bytes().take_while(u8::is_ascii_digit).count();
            let units = w.day_units.iter().chain(&w.week_units).filter(|u| n > 0 && rest[n..].starts_with(**u));
            units.flat_map(|u| w.later.iter().map(|l| [*u, *l].concat())).filter(|t| rest[n..].starts_with(t.as_str())).map(|t| n + t.len()).max()
        };
        let time = || {
            let from = half(rest).unwrap_or(0);
            let ends = rest.char_indices().map(|(i, c)| i + c.len_utf8()).filter(|end| *end > from).take(9);
            let ends = ends.filter(|end| !w.particles.iter().any(|p| rest[..*end].ends_with(p)));
            ends.filter(|end| Time::read(&[w], &rest[..*end]).is_some_and(|t| t.sure && t.h < 24)).last()
        };
        let Some(end) = day.or_else(ahead).or_else(time) else { break };
        let goes_on = |t: &str| t.starts_with(|c: char| c.is_ascii_digit()) || half(t).is_some();
        let mut tail = &rest[end..];
        // `明日の15時` is one time, but `明日の会議の資料` is about the meeting.
        if let Some(t) = w.particles.iter().filter_map(|p| tail.strip_prefix(p).filter(|t| *p != "の" || goes_on(t))).min_by_key(|t| t.len()) {
            tail = t;
        }
        // Where there are such particles, a day without one is the beginning of something else: `今日中に`, or a name.
        if !w.particles.is_empty() && tail.len() + end == rest.len() && !tail.is_empty() && !goes_on(tail) {
            break;
        }
        out += &rest[..end];
        out.push(' ');
        rest = tail;
    }
    out + rest
}

/// `page` is the day that is meant when the text names none.
pub fn parse(text: &str, today: Date, page: Date) -> Option<Entry> {
    read_as(&words(), text, today, page, month_first())
}
/// `month_first`: 5/1 is the first of May.
fn read_as(say: Say, text: &str, today: Date, page: Date, month_first: bool) -> Option<Entry> {
    let mut text = text.to_string();
    if let Some(w) = say.iter().find(|w| w.no_spaces) {
        text = narrow(&text).split_whitespace().map(|p| apart(w, p) + " ").collect();
    }
    let toks: Vec<&str> = text.split_whitespace().collect();
    let low: Vec<String> = toks.iter().map(|t| t.trim_matches([',', ';', '،', '؛']).chars().map(digit).collect::<String>().to_lowercase()).collect();
    let mut day = None;
    let mut minutes = None;
    // The places of the words that make the title.
    let mut words: Vec<usize> = Vec::new();
    let drop = |words: &mut Vec<usize>, of: Of| {
        let last: Vec<String> = words.iter().map(|i| low[*i].clone()).collect();
        words.truncate(words.len() - ends_with(say, of, &last));
    };
    let drop_joiner = |words: &mut Vec<usize>| drop(words, |w| &w.joiners);
    let day_next = |i: usize| i < low.len() && (day_at(say, &toks, &low, i, today).is_some() || date_at(say, &low, i, today).is_some() || phrase(say, |w| &w.tonight, &low, i).is_some());
    // Nothing follows, or nothing but a time.
    let ends = |i: usize| i >= low.len() || time_at(say, &low, i).is_some() || phrase(say, |w| &w.at, &low, i).is_some() || past_at(say, &low, i).is_some();
    // "Tonight" stays in the title when there is no time it could be about: its places, and the first word behind it.
    let mut tonight: Option<std::ops::Range<usize>> = None;
    // "14:00–15:00"
    let mut span = None;
    // "12.50" may be a price. It is a time next to a day or after "at", so until then it stays a word: its place, and the time.
    let mut maybe: Option<(usize, i64)> = None;
    let mut after_day = false;
    // A day of the week was named, or a date. Of the two the date counts: "Friday 8 January".
    let (mut weekday, mut dated) = (false, false);
    let mut i = 0;
    while i < toks.len() {
        let beside_day = std::mem::take(&mut after_day);
        if day.is_none() {
            if let Some(n) = phrase(say, |w| &w.tonight, &low, i) {
                (day, tonight) = (Some(today), Some(i..i + n));
                words.extend(i..i + n);
                i += n;
                continue;
            }
            let joined = |of: Of| ends_with(say, of, &low[..i]) > 0;
            // At the beginning "31/12" is a day, and "1/2" half of something.
            let large = || low[i].split(['/', '.']).any(|n| n.parse().is_ok_and(|n: u32| n > 12));
            let near = i > 0 && low[i - 1].contains(':') || i == 0 && large() || joined(|w| &w.joiners) && !joined(|w| &w.at);
            let two = |t: &str| t.len() == 6 && t.ends_with('.');
            let written = numbers(&low[i], today, month_first).filter(|(_, sure)| *sure || (low[i].contains('/') || near || two(&low[i])) && (near || ends(i + 1)));
            // "on the 3rd", "le 3", but not "on the 3rd floor".
            let number = || {
                let bare = low[i].bytes().all(|c| c.is_ascii_digit());
                let the = (i > 0 && low[i - 1] == "the") as usize;
                let before = &low[..i - the];
                let dated = joined(|w| &w.dated) || !bare && ends_with(say, |w| &w.joiners, before) > 0 && ends_with(say, |w| &w.at, before) == 0;
                day_number(&low[i]).filter(|_| dated && ends(i + 1) && month(say, low.get(i + 1).map_or("", String::as_str)).is_none()).and_then(|n| next_with(n, today))
            };
            if let Some(d) = written.map(|w| w.0).or_else(number) {
                (day, dated, after_day) = (Some(d), true, true);
                if words.last().is_some_and(|w| low[*w] == "the") {
                    words.pop();
                }
                drop(&mut words, |w| &w.dated);
                drop_joiner(&mut words);
                i += 1;
                continue;
            }
        }
        if day.is_none() || weekday && beside_day {
            if let Some((d, n)) = date_at(say, &low, i, today) {
                (day, weekday, dated, after_day) = (Some(d), false, true, true);
                // "on the 5th of January"
                if words.last().is_some_and(|w| low[*w] == "the") {
                    words.pop();
                }
                drop_joiner(&mut words);
                i += n;
                continue;
            }
        }
        if dated && beside_day {
            if let Some((_, n)) = day_at(say, &toks, &low, i, today) {
                i += n;
                continue;
            }
        }
        let noon = minutes.is_none() && phrase(say, |w| &w.noon, &low, i) == Some(1);
        if noon && (beside_day || ends_with(say, |w| &w.at, &low[..i]) > 0 || day_next(i + 1)) {
            minutes = Some(720);
            drop_joiner(&mut words);
            i += 1;
            continue;
        }
        if minutes.is_none() {
            if let Some((m, n, said)) = from_to(say, &toks, &low, i) {
                (minutes, span) = (Some(m), Some(said));
                drop(&mut words, |w| &w.from);
                drop_joiner(&mut words);
                i += n;
                continue;
            }
            // "at 9" alone could be anything, but not next to a day.
            let after = ends_with(say, |w| &w.at, &low[..i]) > 0 || tonight.as_ref().is_some_and(|t| t.end == i);
            let alone = || bare_hour(&low[i]).filter(|_| after && (day.is_some() && i + 1 == low.len() || day_next(i + 1))).map(|m| (m, 1));
            if let Some((m, n)) = past_at(say, &low, i).or_else(alone) {
                minutes = Some(m);
                drop_joiner(&mut words);
                i += n;
                continue;
            }
            if let Some((m, n, dotted, _)) = time_at(say, &low, i) {
                if dotted && !beside_day && ends_with(say, |w| &w.at, &low[..i]) == 0 {
                    maybe = Some((words.len(), m));
                    words.push(i);
                    i += 1;
                    continue;
                }
                minutes = Some(m);
                drop_joiner(&mut words);
                i += n;
                continue;
            }
        }
        if day.is_none() {
            if let Some((d, n)) = day_at(say, &toks, &low, i, today) {
                weekday = phrase(say, |w| &w.today, &low, i).is_none() && phrase(say, |w| &w.tomorrow, &low, i).is_none();
                day = Some(d);
                after_day = true;
                if let Some((_, m)) = maybe.filter(|m| minutes.is_none() && m.0 + 1 == words.len()) {
                    minutes = Some(m);
                    words.pop();
                }
                drop_joiner(&mut words);
                i += n;
                continue;
            }
        }
        words.push(i);
        i += 1;
    }
    if let (Some(t), Some(m)) = (tonight, minutes) {
        words.retain(|w| !t.contains(w));
        // Twelve at night is the beginning of the next day.
        (day, minutes) = match m {
            0..=59 | 720..=779 => (Some(today.add(1)), Some(m % 720)),
            60..=719 => (day, Some(m + 720)),
            _ => (day, minutes),
        };
    }
    let mut title = words.iter().map(|i| toks[*i]).collect::<Vec<_>>().join(" ").trim_matches([',', ' ']).to_string();
    if title.is_empty() {
        return None;
    }
    if let Some(s) = span {
        title += &format!(" ({s})");
    }
    Some(Entry { title, day: day.unwrap_or(page), minutes })
}

/// The wide letters and signs of a Chinese or Japanese keyboard as ordinary ones.
/// The digits of Arabic and Persian as the ones everybody has.
pub fn digit(c: char) -> char {
    let zero = match c {
        '\u{660}'..='\u{669}' => 0x660,
        '\u{6f0}'..='\u{6f9}' => 0x6f0,
        _ => return c,
    };
    (b'0' + (c as u32 - zero) as u8) as char
}
fn narrow(text: &str) -> String {
    let one = |c: char| match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '\u{3000}' => ' ',
        c => digit(c),
    };
    text.chars().map(one).collect()
}
/// `timer 25`, `minutnik 1h 30m`, `10分タイマー` → seconds. The word may be of any language, nothing else is written like this.
pub fn timer(text: &str) -> Option<i64> {
    let text = narrow(text.trim()).to_lowercase();
    locales().iter().map(Locale::words).find_map(|w| {
        let long = w.timer.iter().find_map(|t| {
            let behind = text.strip_prefix(t).filter(|r| w.no_spaces || r.starts_with(char::is_whitespace));
            behind.or_else(|| text.strip_suffix(t).filter(|_| w.no_spaces))
        })?;
        length(&[words(), vec![w]].concat(), long)
    })
}
/// `25`, `10m`, `1h 30m`, `90s`, `1:30` → seconds.
pub fn duration(text: &str) -> Option<i64> {
    length(&words(), &narrow(text))
}
fn length(say: Say, text: &str) -> Option<i64> {
    let t = text.trim().to_lowercase();
    if let Ok(m) = t.parse::<i64>() {
        return (1..=1440).contains(&m).then(|| m * 60);
    }
    if let Some((m, s)) = t.split_once(':') {
        let v = m.trim().parse::<i64>().ok()?.checked_mul(60)?.checked_add(s.trim().parse().ok()?)?;
        return (v > 0 && v <= DAY_MAX).then_some(v);
    }
    let (mut total, mut num) = (0i64, String::new());
    let mut unit = String::new();
    let mut flush = |num: &mut String, unit: &mut String| -> Option<()> {
        if num.is_empty() && unit.is_empty() {
            return Some(());
        }
        let k = match unit.as_str() {
            u if has(say, |w| &w.hours, u) => 3600,
            u if has(say, |w| &w.minutes, u) => 60,
            u if has(say, |w| &w.seconds, u) => 1,
            _ => return None,
        };
        let secs = (num.replace(',', ".").parse::<f64>().ok()? * k as f64).round();
        if !(0.0..=DAY_MAX as f64).contains(&secs) {
            return None;
        }
        total = total.checked_add(secs as i64)?;
        num.clear();
        unit.clear();
        Some(())
    };
    let mut last = ' ';
    for c in t.chars() {
        let before = std::mem::replace(&mut last, c);
        if c.is_ascii_digit() {
            if !unit.is_empty() {
                flush(&mut num, &mut unit)?;
            } else if !num.is_empty() && before.is_whitespace() {
                return None;
            }
            num.push(c);
        } else if matches!(c, '.' | ',') && !num.is_empty() && unit.is_empty() {
            // "1.5h", or "2,5 min" the way it is written in Polish.
            num.push(c);
        } else if c.is_alphabetic() {
            unit.push(c);
        } else if !c.is_whitespace() && !num.is_empty() && unit.is_empty() {
            // "5-10 min" is not 510 of them.
            return None;
        }
    }
    flush(&mut num, &mut unit)?;
    (total > 0 && total <= DAY_MAX).then_some(total)
}
const DAY_MAX: i64 = 86_400;

#[cfg(test)]
mod tests {
    use super::*;
    fn read(say: Say, text: &str, today: Date, page: Date) -> Option<Entry> {
        read_as(say, text, today, page, false)
    }
    fn say(codes: &[&str]) -> Vec<&'static Words> {
        codes.iter().map(|c| crate::i18n::find(c).unwrap().words()).collect()
    }
    fn some() -> Vec<&'static Words> {
        say(&["en", "pl", "ru"])
    }
    #[test]
    fn a_month_of_two_words() {
        let t = Date::new(2026, 12, 24);
        let p = |s: &str| read(&say(&["vi", "en"]), s, t, t).map(|e| (e.title, e.day, e.minutes));
        assert_eq!(p("Nghỉ lễ 12 tháng 3"), Some(("Nghỉ lễ".into(), Date::new(2027, 3, 12), None)));
        assert_eq!(p("Nghỉ lễ 12 tháng 11 15:00"), Some(("Nghỉ lễ".into(), Date::new(2027, 11, 12), Some(900))));
    }
    #[test]
    fn the_month_before_the_day() {
        let t = Date::new(2026, 12, 24);
        let p = |code: &str, s: &str| read(&say(&[code, "en"]), s, t, t).map(|e| (e.title, e.day, e.minutes));
        for (code, s, title) in [("ja", "休暇 3月12日", "休暇"), ("zh-cn", "假期 3月12日", "假期"), ("zh-cn", "假期 3月12号", "假期"), ("ko", "휴가 3월 12일", "휴가"), ("ja", "3月12日 休暇", "休暇")]
        {
            assert_eq!(p(code, s), Some((title.into(), Date::new(2027, 3, 12), None)), "{s}");
        }
        assert_eq!(p("ja", "休暇 11月3日 15:00"), Some(("休暇".into(), Date::new(2027, 11, 3), Some(900))));
    }
    #[test]
    fn arabic() {
        let t = Date::new(2026, 12, 24); // Thursday
        let p = |s: &str| read(&say(&["ar", "en"]), s, t, t).map(|e| (e.title, e.day, e.minutes));
        assert_eq!(p("إجازة 12 مارس"), Some(("إجازة".into(), Date::new(2027, 3, 12), None)));
        assert_eq!(p("إجازة ١٢ مارس"), Some(("إجازة".into(), Date::new(2027, 3, 12), None)));
        assert_eq!(p("غداء 13:00"), Some(("غداء".into(), t, Some(780))));
        assert_eq!(p("طبيب الأسنان غدًا الساعة 3 مساءً"), Some(("طبيب الأسنان".into(), t.add(1), Some(900))));
        assert_eq!(p("اجتماع يوم الأحد 10 صباحا"), Some(("اجتماع".into(), t.add(3), Some(600))));
        assert_eq!(p("سفر بعد 3 أيام"), Some(("سفر".into(), t.add(3), None)));
        assert_eq!(timer("مؤقت ١٠"), Some(600));
        assert_eq!(timer("مؤقت 5 دقائق"), Some(300));
    }
    #[test]
    fn understands() {
        let t = Date::new(2026, 12, 24); // Thursday
        let p = |s: &str| read(&some(), s, t, t).map(|e| (e.title, e.day, e.minutes));
        assert_eq!(p("Dentist 3pm"), Some(("Dentist".into(), t, Some(900))));
        assert_eq!(p("Dentist at 3 pm tomorrow"), Some(("Dentist".into(), t.add(1), Some(900))));
        assert_eq!(p("Dentist at 3 pm, room 5"), Some(("Dentist room 5".into(), t, Some(900))), "as with \"3pm,\"");
        assert_eq!(p("Dentysta jutro o 15:30"), Some(("Dentysta".into(), t.add(1), Some(930))));
        assert_eq!(p("Call Sam on Friday"), Some(("Call Sam".into(), t.add(1), None)));
        assert_eq!(p("Obiad w czwartek 12.00"), Some(("Obiad".into(), t.add(7), Some(720))));
        assert_eq!(p("Стоматолог завтра в 15:30"), Some(("Стоматолог".into(), t.add(1), Some(930))));
        assert_eq!(p("Обед сегодня в 13:00"), Some(("Обед".into(), t, Some(780))));
        assert_eq!(p("Звонок послезавтра"), Some(("Звонок".into(), t.add(2), None)));
        assert_eq!(p("Обед в четверг 12:00"), Some(("Обед".into(), t.add(7), Some(720))));
        for (name, ahead) in [("понедельник", 4), ("вторник", 5), ("среду", 6), ("пятницу", 1), ("субботу", 2), ("воскресенье", 3)] {
            assert_eq!(p(&format!("Звонок в {name}")), Some(("Звонок".into(), t.add(ahead), None)));
        }
        assert_eq!(p("Buy 2 tickets"), Some(("Buy 2 tickets".into(), t, None)));
        assert_eq!(p("15:00"), None);
        assert_eq!(p("  "), None);
    }
    #[test]
    fn a_price_is_not_a_time() {
        let t = Date::new(2026, 12, 24); // Thursday
        let p = |s: &str| read(&some(), s, t, t).map(|e| (e.title, e.day, e.minutes)).unwrap();
        assert_eq!(p("Pay 12.50"), ("Pay 12.50".into(), t, None));
        assert_eq!(p("Pay 12.50 on Friday"), ("Pay 12.50".into(), t.add(1), None));
        assert_eq!(p("Pay 12.50 at 15:00"), ("Pay 12.50".into(), t, Some(900)));
        assert_eq!(p("Spend it on 12.50"), ("Spend it on 12.50".into(), t, None));
        assert_eq!(p("Obiad o 12.30"), ("Obiad".into(), t, Some(750)));
        assert_eq!(p("Lunch at 12.30"), ("Lunch".into(), t, Some(750)));
        assert_eq!(p("Lunch tomorrow at 12.30"), ("Lunch".into(), t.add(1), Some(750)));
        assert_eq!(p("Lunch tomorrow 12.30"), ("Lunch".into(), t.add(1), Some(750)));
        assert_eq!(p("Lunch 12.30 tomorrow"), ("Lunch".into(), t.add(1), Some(750)));
        assert_eq!(p("Lunch 3.30pm"), ("Lunch".into(), t, Some(930)));
        assert_eq!(p("Lunch 3.30 pm"), ("Lunch".into(), t, Some(930)));
    }
    #[test]
    fn short_day_names_only_where_a_day_is_meant() {
        let t = Date::new(2026, 12, 24); // Thursday
        let p = |s: &str| read(&some(), s, t, t).map(|e| (e.title, e.day, e.minutes));
        // After a joiner.
        assert_eq!(p("Call Sam on fri"), Some(("Call Sam".into(), t.add(1), None)));
        assert_eq!(p("Kino w pt"), Some(("Kino".into(), t.add(1), None)));
        // Not the first word, and nothing but a time after it.
        assert_eq!(p("Dentist sat 3pm"), Some(("Dentist".into(), t.add(2), Some(900))));
        assert_eq!(p("Dentist sat 3 pm"), Some(("Dentist".into(), t.add(2), Some(900))));
        assert_eq!(p("Dentysta sob 15:30"), Some(("Dentysta".into(), t.add(2), Some(930))));
        assert_eq!(p("Dentist sat"), Some(("Dentist".into(), t.add(2), None)));
        // Ordinary words.
        assert_eq!(p("Watch the sun rise"), Some(("Watch the sun rise".into(), t, None)));
        assert_eq!(p("Watch the sun"), Some(("Watch the sun".into(), t, None)));
        assert_eq!(p("Get wed in Vegas"), Some(("Get wed in Vegas".into(), t, None)));
        assert_eq!(p("Sat exam"), Some(("Sat exam".into(), t, None)));
        // Full names keep working anywhere.
        assert_eq!(p("Saturday brunch"), Some(("brunch".into(), t.add(2), None)));
        assert_eq!(p("Brunch the saturday"), Some(("Brunch the".into(), t.add(2), None)));
    }
    #[test]
    fn other_languages() {
        let t = Date::new(2026, 12, 24); // Thursday
        let all = [
            ("de", "Zahnarzt morgen um 15 Uhr", "Zahnarzt", 1, Some(900)),
            ("de", "Zahnarzt übermorgen 15 Uhr 30", "Zahnarzt", 2, Some(930)),
            ("de", "Essen am Samstag 12.30 Uhr", "Essen", 2, Some(750)),
            ("de", "Kino Sa 20 Uhr", "Kino", 2, Some(1200)),
            ("de", "Was tun", "Was tun", 0, None),
            ("fr", "Dentiste demain à 15h30", "Dentiste", 1, Some(930)),
            ("fr", "déjeuner 13h", "déjeuner", 0, Some(780)),
            ("fr", "Appeler Luc après-demain", "Appeler Luc", 2, None),
            ("fr", "Dîner samedi 20 h", "Dîner", 2, Some(1200)),
            ("es", "Dentista mañana a las 15:30", "Dentista", 1, Some(930)),
            ("es", "Dentista pasado mañana a las 9", "Dentista", 2, Some(540)),
            ("es", "Comer el sábado 14:00", "Comer", 2, Some(840)),
            ("es", "Cena a las 9 de la noche", "Cena", 0, Some(1260)),
            ("it", "Dentista domani alle ore 15:30", "Dentista", 1, Some(930)),
            ("it", "Cena sabato alle 20:00", "Cena", 2, Some(1200)),
            ("pt", "Dentista amanhã às 15h30", "Dentista", 1, Some(930)),
            ("pt", "Ligar depois de amanhã às 9h", "Ligar", 2, Some(540)),
            ("pt", "Jantar no sábado 20:00", "Jantar", 2, Some(1200)),
            ("pt", "A segunda parte", "A segunda parte", 0, None),
            ("pt", "Depois de amanhã, 9h dentista", "dentista", 2, Some(540)),
            ("pt", "Ligar depois de comer", "Ligar depois de comer", 0, None),
            ("pt", "Dentista 9h amanhã", "Dentista", 1, Some(540)),
            ("cs", "Zubař zítra v 15:30", "Zubař", 1, Some(930)),
            ("cs", "Oběd v sobotu 12:00", "Oběd", 2, Some(720)),
            ("hu", "Fogorvos holnap 15 óra", "Fogorvos", 1, Some(900)),
            ("hu", "Ebéd szombaton 12:30", "Ebéd", 2, Some(750)),
            ("hu", "Holnapután hívd Annát", "hívd Annát", 2, None),
            ("tr", "Dişçi yarın 15:30'da", "Dişçi", 1, Some(930)),
            ("tr", "Yemek cumartesi saat 13:00", "Yemek", 2, Some(780)),
            ("tr", "Yemek akşam 8", "Yemek", 0, Some(1200)),
            ("tr", "Annemi ara öbür gün", "Annemi ara", 2, None),
            ("vi", "Nha sĩ ngày mai lúc 15h30", "Nha sĩ", 1, Some(930)),
            ("vi", "Ăn trưa thứ bảy 12 giờ", "Ăn trưa", 2, Some(720)),
            ("vi", "Họp 3 giờ chiều", "Họp", 0, Some(900)),
            ("ko", "내일 오후 3시 치과", "치과", 1, Some(900)),
            ("ko", "토요일 12시 30분 점심", "점심", 2, Some(750)),
            ("ko", "내일 15:30에 치과", "치과", 1, Some(930)),
            ("zh-cn", "明天下午3点看牙医", "看牙医", 1, Some(900)),
            ("zh-cn", "周六12点半午餐", "午餐", 2, Some(750)),
            ("zh-cn", "后天 15：30 开会", "开会", 2, Some(930)),
            ("zh-cn", "买2张票", "买2张票", 0, None),
            ("zh-tw", "明天下午3點30分看牙醫", "看牙醫", 1, Some(930)),
            ("zh-tw", "看牙醫 星期六 15:30", "看牙醫", 2, Some(930)),
            ("ja", "明日の15時に歯医者", "歯医者", 1, Some(900)),
            ("ja", "明後日 15時30分 会議", "会議", 2, Some(930)),
            ("ja", "土曜日に買い物", "買い物", 2, None),
            ("ja", "午後３時に電話", "電話", 0, Some(900)),
            ("ja", "明日の会議の資料", "明日の会議の資料", 0, None),
            ("ja", "今日中に返事", "今日中に返事", 0, None),
        ];
        let wrong = all.iter().filter_map(|(code, text, title, ahead, time)| {
            let e = read(&say(&["en", code]), text, t, t)?;
            let got = (e.title.as_str(), e.day.days() - t.days(), e.minutes);
            (got != (*title, *ahead, *time)).then(|| format!("{code}: {text} -> {got:?}"))
        });
        assert_eq!(wrong.collect::<Vec<_>>(), Vec::<String>::new());
    }
    #[test]
    fn a_page_of_another_day() {
        let (t, page) = (Date::new(2026, 12, 24), Date::new(2026, 12, 30));
        let p = |s: &str| read(&some(), s, t, page).map(|e| (e.title, e.day));
        assert_eq!(p("Lunch 13:00"), Some(("Lunch".into(), page)), "no day is named");
        assert_eq!(p("Lunch today 13:00"), Some(("Lunch".into(), t)));
        assert_eq!(p("Obiad dzisiaj"), Some(("Obiad".into(), t)));
        assert_eq!(p("Lunch tomorrow"), Some(("Lunch".into(), t.add(1))));
        // Only the first day counts, also when it is today.
        assert_eq!(p("Today read the Monday report"), Some(("read the Monday report".into(), t)));
    }
    #[test]
    fn durations() {
        for (s, v) in [
            ("25", 1500),
            ("10m", 600),
            ("1h 30m", 5400),
            ("1ч 30м", 5400),
            ("2 часа 5 минут", 7500),
            ("1,5 ч", 5400),
            ("90 сек", 90),
            ("1 минута 30 секунд", 90),
            ("1h30", 0),
            ("90s", 90),
            ("1:30", 90),
            ("5 min", 300),
            ("0", 0),
            ("abc", 0),
            ("99999999999999999999h", 0),
            ("1.5h", 5400),
            ("2,5 min", 150),
            ("0.5 h 10m", 2400),
            ("1..5h", 0),
            ("1.5", 0),
            ("5-10 min", 0),
            ("1 minute", 60),
            ("30 seconds", 30),
            ("2 hrs 1 second", 7201),
            ("1 godzinę 2 minuty", 3720),
            ("45 sekund", 45),
            ("5/10m", 0),
            ("1 30m", 0),
            ("1h, 30m", 5400),
            ("5 m", 300),
            ("5m!", 300),
        ] {
            assert_eq!(length(&some(), s).unwrap_or(0), v, "{s}");
        }
        for (s, v) in [
            ("Timer 10 Minuten", 600),
            ("minuteur 1h 30min", 5400),
            ("计时10分钟", 600),
            ("10分タイマー", 600),
            ("タイマー １時間３０分", 5400),
            ("타이머 25", 1500),
            ("zamanlayıcı 90 sn", 90),
            ("hẹn giờ 5 phút", 300),
            ("timer", 0),
            ("timers 10", 0),
        ] {
            assert_eq!(timer(s).unwrap_or(0), v, "{s}");
        }
    }
    #[test]
    fn a_written_date_is_a_day() {
        let t = Date::new(2026, 12, 24); // Thursday
        let next = |m, d| Date::new(2027, m, d);
        for (code, s, title, day, time) in [
            ("en", "Dentist 5 January 3pm", "Dentist", next(1, 5), Some(900)),
            ("en", "Dentist on Friday 8 January at 3pm", "Dentist", next(1, 8), Some(900)),
            ("en", "Dentist 8 January, Friday, 3pm", "Dentist", next(1, 8), Some(900)),
            ("en", "Dentist January 5th 3pm", "Dentist", next(1, 5), Some(900)),
            ("en", "Dentist on the 5th of January", "Dentist", next(1, 5), None),
            ("en", "Dentist 3pm 5 Jan", "Dentist", next(1, 5), Some(900)),
            ("en", "Party 31 December", "Party", Date::new(2026, 12, 31), None),
            ("en", "Trip 5 January 2028", "Trip", Date::new(2028, 1, 5), None),
            ("en", "Trip 2027-02-03 9:00", "Trip", next(2, 3), Some(540)),
            ("en", "Party 29 February", "Party", Date::new(2028, 2, 29), None),
            ("de", "Zahnarzt am 5. Januar um 15 Uhr", "Zahnarzt", next(1, 5), Some(900)),
            ("fr", "Dentiste le 5 janvier à 15h30", "Dentiste", next(1, 5), Some(930)),
            ("es", "Dentista el 5 de enero 15:30", "Dentista", next(1, 5), Some(930)),
            ("pl", "Dentysta 5 stycznia o 15:30", "Dentysta", next(1, 5), Some(930)),
            // No dates.
            ("en", "Buy 5 pens", "Buy 5 pens", t, None),
            ("en", "Maybe 40 January", "Maybe 40 January", t, None),
            ("en", "March with 5 friends", "March with 5 friends", t, None),
        ] {
            let e = read(&say(&["en", code]), s, t, t).unwrap();
            assert_eq!((e.title.as_str(), e.day, e.minutes), (title, day, time), "{s}");
        }
    }
    #[test]
    fn common_ways_to_write_a_time() {
        let t = Date::new(2026, 12, 24);
        for (s, title, ahead, m) in [
            ("Dentist tomorrow at 3 p.m.", "Dentist", 1, Some(900)),
            ("Dentist tomorrow 3p.m.", "Dentist", 1, Some(900)),
            ("Dentist at 9 a.m.", "Dentist", 0, Some(540)),
            ("Dentist @3pm", "Dentist", 0, Some(900)),
            ("Lunch tomorrow at noon", "Lunch", 1, Some(720)),
            ("Lunch noon tomorrow", "Lunch", 1, Some(720)),
            ("Fix the noon bug", "Fix the noon bug", 0, None),
            ("Dentist day after tomorrow 3pm", "Dentist", 2, Some(900)),
            ("Dentist the day after tomorrow", "Dentist", 2, None),
            ("Write to @sam", "Write to @sam", 0, None),
        ] {
            let e = read(&say(&["en"]), s, t, t).unwrap();
            assert_eq!((e.title.as_str(), e.day, e.minutes), (title, t.add(ahead), m), "{s}");
        }
    }
    #[test]
    fn names_and_nouns_are_not_days() {
        let t = Date::new(2026, 12, 24); // Thursday
        for (codes, s, title, ahead, time) in [
            (["fr", "en"], "Aller à la mer", "Aller à la mer", 0, None),
            (["fr", "en"], "Appeler Sam", "Appeler Sam", 0, None),
            (["fr", "en"], "Déjeuner avec Sam 13h", "Déjeuner avec Sam", 0, Some(780)),
            (["fr", "en"], "Donner les clés à Sam", "Donner les clés à Sam", 0, None),
            (["fr", "en"], "Dentiste sam 13h", "Dentiste", 2, Some(780)),
            (["en", "de"], "What to do", "What to do", 0, None),
            (["en", "de"], "What to do 3pm", "What to do", 0, Some(900)),
            (["de", "en"], "Treffen Do 15 Uhr", "Treffen", 7, Some(900)),
        ] {
            let e = read(&say(&codes), s, t, t).unwrap();
            assert_eq!((e.title.as_str(), e.day, e.minutes), (title, t.add(ahead), time), "{s}");
        }
    }
    /// Texts, titles, days and minutes, on a Sunday.
    fn all_of(codes: &[&str], all: &[(&str, &str, Date, Option<i64>)]) {
        let t = Date::new(2026, 12, 27);
        let wrong = all.iter().filter_map(|(s, title, day, time)| {
            let e = read(&say(codes), s, t, t)?;
            ((e.title.as_str(), e.day, e.minutes) != (*title, *day, *time)).then(|| format!("{s} -> {e:?}"))
        });
        assert_eq!(wrong.collect::<Vec<_>>(), Vec::<String>::new(), "{codes:?}");
    }
    #[test]
    fn days_said_from_here() {
        let on = |m, d| Date::new(if m == 12 { 2026 } else { 2027 }, m, d);
        all_of(
            &["en"],
            &[
                ("Dentist in 3 days", "Dentist", on(12, 30), None),
                ("Dentist in 3 days at 3pm", "Dentist", on(12, 30), Some(900)),
                ("Trip in 2 weeks", "Trip", on(1, 10), None),
                ("Trip in a week", "Trip", on(1, 3), None),
                ("Meeting next Monday 14:00", "Meeting", on(12, 28), Some(840)),
                ("Meeting on next Friday", "Meeting", on(1, 1), None),
                ("Call this Sunday 9pm", "Call", on(12, 27), Some(1260)),
                ("Submit report by Friday", "Submit report", on(1, 1), None),
                ("What to do next", "What to do next", on(12, 27), None),
                ("Buy bread in 3 shops", "Buy bread in 3 shops", on(12, 27), None),
                ("Log in days", "Log in days", on(12, 27), None),
                ("Next steps", "Next steps", on(12, 27), None),
                ("Run in 99999999999999999999 days", "Run in 99999999999999999999 days", on(12, 27), None),
            ],
        );
        // "Next Friday" on a Thursday is not tomorrow.
        let thursday = Date::new(2026, 12, 24);
        assert_eq!(read(&say(&["en"]), "Lunch next Friday", thursday, thursday).unwrap().day, on(1, 1));
        assert_eq!(read(&say(&["en"]), "Lunch next Monday", thursday, thursday).unwrap().day, on(12, 28));
        for (code, s, title, day, time) in [
            ("de", "Zahnarzt in 3 Tagen", "Zahnarzt", on(12, 30), None),
            ("de", "Zahnarzt nächsten Montag um 15 Uhr", "Zahnarzt", on(12, 28), Some(900)),
            ("de", "Bericht bis Freitag", "Bericht", on(1, 1), None),
            ("fr", "Dentiste dans 2 semaines", "Dentiste", on(1, 10), None),
            ("fr", "Dentiste lundi prochain 15h", "Dentiste", on(12, 28), Some(900)),
            ("es", "Dentista dentro de 3 días", "Dentista", on(12, 30), None),
            ("es", "Dentista el lunes que viene", "Dentista", on(12, 28), None),
            ("it", "Dentista tra 3 giorni", "Dentista", on(12, 30), None),
            ("pt", "Dentista daqui a 3 dias", "Dentista", on(12, 30), None),
            ("pl", "Dentysta za 3 dni", "Dentysta", on(12, 30), None),
            ("pl", "Dentysta w przyszły piątek", "Dentysta", on(1, 1), None),
            ("cs", "Zubař za 2 týdny", "Zubař", on(1, 10), None),
            ("hu", "Fogorvos 3 nap múlva", "Fogorvos", on(12, 30), None),
            ("ru", "Врач через 3 дня", "Врач", on(12, 30), None),
            ("tr", "Dişçi 3 gün sonra", "Dişçi", on(12, 30), None),
            ("ru", "Врач через неделю", "Врач", on(1, 3), None),
            ("pl", "Dentysta za tydzień o 15:00", "Dentysta", on(1, 3), Some(900)),
            ("cs", "Zubař za týden", "Zubař", on(1, 3), None),
            ("ar", "سفر بعد أسبوع", "سفر", on(1, 3), None),
            ("ar", "سفر بعد أسبوعين", "سفر", on(1, 10), None),
            ("ar", "سفر بعد يومين الساعة ٣ ونصف مساء", "سفر", on(12, 29), Some(930)),
            ("ar", "سفر بعد ٣ أيام", "سفر", on(12, 30), None),
            ("ar", "اجتماع الساعة ٩ وربع", "اجتماع", on(12, 27), Some(555)),
            ("vi", "Nha sĩ 3 ngày nữa", "Nha sĩ", on(12, 30), None),
            ("ko", "3일 후 치과", "치과", on(12, 30), None),
            ("ja", "3日後に歯医者", "歯医者", on(12, 30), None),
            ("zh-cn", "3天后看牙医", "看牙医", on(12, 30), None),
        ] {
            all_of(&["en", code], &[(s, title, day, time)]);
        }
    }
    #[test]
    fn dates_in_numbers() {
        let on = |m, d| Date::new(if m == 12 { 2026 } else { 2027 }, m, d);
        let t = on(12, 27);
        all_of(
            &["en"],
            &[
                ("Party 31/12", "Party", on(12, 31), None),
                ("Party 12/31 at 8pm", "Party", on(12, 31), Some(1200)),
                ("Pay rent 1/1", "Pay rent", on(1, 1), None),
                ("Dentist on 5/1 3pm", "Dentist", on(1, 5), Some(900)),
                ("Trip 05/01/2028", "Trip", Date::new(2028, 1, 5), None),
                ("Trip 5.1.2028", "Trip", Date::new(2028, 1, 5), None),
                ("Trip 31.12.", "Trip", on(12, 31), None),
                ("Exam on the 3rd", "Exam", on(1, 3), None),
                ("Exam on the 30th 9:00", "Exam", on(12, 30), Some(540)),
                ("Doctor January 15th at 9", "Doctor", on(1, 15), Some(540)),
                // No days.
                ("Buy 1/2 cup of sugar", "Buy 1/2 cup of sugar", t, None),
                ("Support 24/7", "Support 24/7", t, None),
                ("1/2 cup of sugar", "1/2 cup of sugar", t, None),
                ("31/12 party with Sam", "party with Sam", on(12, 31), None),
                ("Sell it at 1/2 price", "Sell it at 1/2 price", t, None),
                ("Install version 2.0.", "Install version 2.0.", t, None),
                ("Call 555-1230", "Call 555-1230", t, None),
                ("Order 100/200/3", "Order 100/200/3", t, None),
                ("Fix 13/14/15", "Fix 13/14/15", t, None),
                ("Meet on the 3rd floor", "Meet on the 3rd floor", t, None),
                ("Win the 3rd", "Win the 3rd", t, None),
                ("Score 45/50", "Score 45/50", t, None),
            ],
        );
        all_of(&["en", "de"], &[("Zahnarzt am 3. um 15 Uhr", "Zahnarzt", on(1, 3), Some(900))]);
        all_of(&["en", "fr"], &[("Dentiste le 3", "Dentiste", on(1, 3), None)]);
        // Where the month comes first.
        let e = |s: &str, first| read_as(&say(&["en"]), s, t, t, first).unwrap().day;
        assert_eq!((e("Dentist 1/5", false), e("Dentist 1/5", true), e("Dentist 31/12", true)), (Date::new(2027, 5, 1), on(1, 5), on(12, 31)));
    }
    #[test]
    fn tonight_and_from_to() {
        let t = Date::new(2026, 12, 27);
        all_of(
            &["en"],
            &[
                ("Call mum tonight at 8", "Call mum", t, Some(1200)),
                ("Call mum at 8 tonight", "Call mum", t, Some(1200)),
                ("Call mum tonight 8:30", "Call mum", t, Some(1230)),
                ("Call mum tonight 9pm", "Call mum", t, Some(1260)),
                ("Party tonight at 12", "Party", t.add(1), Some(0)),
                ("Call mum tonight", "Call mum tonight", t, None),
                ("Dentist tomorrow at 9", "Dentist", t.add(1), Some(540)),
                ("Dentist tomorrow at 3", "Dentist", t.add(1), Some(900)),
                ("Meet tomorrow at 5 Main Street", "Meet at 5 Main Street", t.add(1), None),
                ("Meet at 5", "Meet at 5", t, None),
                ("Sync 10-11am tomorrow", "Sync (10–11am)", t.add(1), Some(600)),
                ("Sync 11-1pm", "Sync (11–1pm)", t, Some(660)),
                ("Sync tomorrow 14:00-15:00", "Sync (14:00–15:00)", t.add(1), Some(840)),
                ("Sync 14:00 - 15:00", "Sync (14:00–15:00)", t, Some(840)),
                ("Sync 2 to 3pm", "Sync (2–3pm)", t, Some(840)),
                ("Meeting at quarter past 3", "Meeting", t, Some(915)),
                ("Meeting half past 9 tomorrow", "Meeting", t.add(1), Some(570)),
                ("Meeting quarter to 4 pm", "Meeting", t, Some(945)),
                ("Read pages 10-11", "Read pages 10-11", t, None),
                ("Cut it in half past the line", "Cut it in half past the line", t, None),
            ],
        );
        for (code, s, title, time) in [
            ("de", "Kino heute Abend um 8", "Kino", 1200),
            ("de", "Treffen 14 bis 15 Uhr", "Treffen (14–15 Uhr)", 840),
            ("fr", "Dîner ce soir à 8h", "Dîner", 1200),
            ("es", "Cena esta noche a las 9", "Cena", 1260),
            ("pl", "Kino dziś wieczorem o 8", "Kino", 1200),
            ("ru", "Кино сегодня вечером в 8", "Кино", 1200),
            ("tr", "Yemek bu akşam 8", "Yemek", 1200),
            ("ja", "今夜8時に電話", "電話", 1200),
            ("zh-cn", "今晚8点吃饭", "吃饭", 1200),
        ] {
            all_of(&["en", code], &[(s, title, t, Some(time))]);
        }
    }
}
