//! Finds one-time codes in notification text. Runs on this PC only.

/// These count as whole words only: "otp" is in "footprint", and "kod" in a car.
const WORDS: &[&str] = &["code", "otp", "kod", "kodu", "kodem", "kodunuz", "código", "codigo", "codice", "код", "кода", "кодом", "kód"];
/// These may go on, as "weryfik" does in "weryfikacyjny".
const BEGINNINGS: &[&str] = &[
    "one-time",
    "one time",
    "passcode",
    "verification",
    "verify",
    "login",
    "log in",
    "sign in",
    "sign-in",
    "2fa",
    "hasło jednorazowe",
    "weryfik",
    "logowani",
    "zalogowani",
    "autoryz",
    "uwierzyteln",
    "bestätigung",
    "bestatigung",
    "doğrulama",
    "şifre",
    "mã xác",
];
/// Languages that write words together, or put something in front of them.
const PARTS: &[&str] = &[
    "验证码",
    "校验码",
    "动态码",
    "确认码",
    "安全码",
    "登录码",
    "一次性密码",
    "驗證碼",
    "動態碼",
    "確認碼",
    "安全碼",
    "一次性密碼",
    "認証",
    "確認コード",
    "確認番号",
    "ワンタイム",
    "パスコード",
    "인증번호",
    "인증 번호",
    "인증코드",
    "인증 코드",
    "확인 코드",
    "رمز",
    "كود",
    "التحقق",
];
/// Other codes, and programs that have one in their name.
const OTHERS: &[&str] = &[
    "code review",
    "source code",
    "visual studio code",
    "vs code",
    "claude code",
    "t3 code",
    "error code",
    "exit code",
    "status code",
    "zip code",
    "postal code",
    "area code",
    "country code",
    "tracking code",
    "bar code",
    "qr code",
    "dress code",
    "barcode",
    "postcode",
    "qrcode",
    "vscode",
];
const ADVERTS: &[&str] = &["% off", "discount", "promo", "coupon", "voucher", "rabat", "gutschein", "código de descuento", "code promo", "خصم"];
/// A parcel on its way has a code too, but nobody signs in with it.
const PARCELS: &[&str] = &["track it", "track your", "tracking", "shipped", "sendungsnummer", "numéro de suivi", "número de seguimiento", "numer przesyłki"];
const MONEY: &[&str] =
    &["egp", "usd", "eur", "gbp", "pln", "zł", "zl", "kč", "czk", "huf", "chf", "sar", "aed", "inr", "rs", "uah", "rub", "₽", "грн", "руб", "tl", "jpy", "cny", "جنيه", "ريال", "درهم"];

/// Where a text speaks of codes and signing in: from and to, in letters of the small text.
fn hints(low: &[char]) -> Vec<(usize, usize)> {
    let all = |words: &[&str], before: bool, after: bool| -> Vec<(usize, usize)> {
        let mut v = vec![];
        for w in words {
            let w: Vec<char> = w.chars().collect();
            for (i, part) in low.windows(w.len()).enumerate() {
                let end = i + w.len();
                let fits = |bound: bool, c: Option<&char>| !bound || c.is_none_or(|c| !c.is_alphanumeric());
                if part == w && fits(before, i.checked_sub(1).and_then(|i| low.get(i))) && fits(after, low.get(end)) {
                    v.push((i, end));
                }
            }
        }
        v
    };
    let others = all(OTHERS, true, true);
    // "Sicherheitscode" is one word.
    let mut v = [all(WORDS, true, true), all(&["code"], false, true), all(BEGINNINGS, true, false), all(PARTS, false, false)].concat();
    v.retain(|h| !others.iter().any(|o| o.0 <= h.0 && h.1 <= o.1));
    v
}

fn like_a_year(tok: &str) -> bool {
    tok.len() == 4 && tok.bytes().all(|c| c.is_ascii_digit()) && (tok.starts_with("19") || tok.starts_with("20"))
}
fn plausible(tok: &str) -> bool {
    let n = tok.chars().count();
    let digits = tok.chars().filter(|c| c.is_ascii_digit()).count();
    if digits == n {
        return (4..=8).contains(&n);
    }
    // Mixed codes: 6-8 characters, upper case only, at least one digit.
    (6..=8).contains(&n) && digits >= 1 && tok.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// Something like `2024` is most likely a year. It is a code right after words that say so: "code is 2024", "Kod: 2024".
fn said_to_be(before: &str, after: &str) -> bool {
    const NAMES: [&str; 17] = ["code", "otp", "kod", "código", "codigo", "codice", "код", "kód", "kodu", "kodunuz", "mã xác minh", "mã xác thực", "码", "碼", "コード", "番号", "번호"];
    // The start of a date, a time or a number.
    if after.starts_with(['-', '/', ':']) || after.strip_prefix('.').is_some_and(|a| a.starts_with(|c: char| c.is_ascii_digit())) {
        return false;
    }
    let before = before.trim_end().to_lowercase();
    [":", "：", " is", " to", "是", "为", "為", "は"].iter().any(|s| before.strip_suffix(s).is_some_and(|b| NAMES.iter().any(|n| b.trim_end().ends_with(n))))
}

pub fn find(text: &str) -> Option<String> {
    // Arabic has digits of its own.
    let own = |c: char| match c {
        '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
        c => c,
    };
    let text: String = text.chars().map(own).collect();
    // Small letters can be more than the large ones they come from, so each remembers its place in the text.
    let (low, places): (Vec<char>, Vec<usize>) = text.chars().enumerate().flat_map(|(i, c)| c.to_lowercase().map(move |c| (c, i))).unzip();
    let hints: Vec<(usize, usize)> = hints(&low).into_iter().map(|(a, b)| (places[a], places[b - 1] + 1)).collect();
    if hints.is_empty() {
        return None;
    }
    let small: String = low.iter().collect();
    if ADVERTS.iter().chain(PARCELS).any(|a| small.contains(a)) && !["verif", "otp", "one-time", "login", "weryfik"].iter().any(|s| small.contains(s)) {
        return None;
    }
    let bytes: Vec<char> = text.chars().collect();
    let mut toks: Vec<(usize, String, bool)> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphanumeric() {
            let s = i;
            while i < bytes.len() && bytes[i].is_ascii_alphanumeric() {
                i += 1;
            }
            let money = s > 0 && matches!(bytes[s - 1], '$' | '€' | '£' | '#' | '.' | ',' | ':' | '/' | '+' | '@')
                || i < bytes.len() && matches!(bytes[i], ':' | '/' | '%' | '@')
                || i + 1 < bytes.len() && matches!(bytes[i], '.' | ',') && bytes[i + 1].is_ascii_digit();
            let bad = money && !(s > 0 && bytes[s - 1] == ':' && (s < 2 || !bytes[s - 2].is_ascii_digit()));
            toks.push((s, bytes[s..i].iter().collect(), bad || i < bytes.len() && matches!(bytes[i], '€' | '$' | '£' | '₽' | '元' | '円' | '원')));
        } else {
            i += 1;
        }
    }
    // "800 555 0199" and "800-555-0199" are telephone numbers, and no part of them is a code.
    let sign = |a: &(usize, String, bool), b: &(usize, String, bool)| {
        let end = a.0 + a.1.len();
        (b.0 == end + 1 && [a, b].iter().all(|t| t.1.bytes().all(|c| c.is_ascii_digit()))).then(|| bytes[end])
    };
    for i in 2..toks.len() {
        let first = sign(&toks[i - 2], &toks[i - 1]);
        if first.is_some() && first == sign(&toks[i - 1], &toks[i]) {
            toks[i - 2..=i].iter_mut().for_each(|t| t.2 = true);
        }
    }
    // "482 913" and "482-913" are one code.
    let mut cands: Vec<(usize, String)> = Vec::new();
    for w in toks.windows(2) {
        let d3 = |t: &str| t.len() == 3 && t.bytes().all(|c| c.is_ascii_digit());
        if d3(&w[0].1) && d3(&w[1].1) && w[1].0 == w[0].0 + 4 && !w[0].2 && !w[1].2 {
            cands.push((w[0].0, format!("{}{}", w[0].1, w[1].1)));
        }
    }
    let part = |r: &[char]| r.iter().collect::<String>();
    let year = |at: usize, t: &str| like_a_year(t) && !said_to_be(&part(&bytes[..at]), &part(&bytes[at + 4..]));
    cands.extend(toks.iter().filter(|t| !t.2 && plausible(&t.1) && !year(t.0, &t.1)).map(|t| (t.0, t.1.clone())));
    // "125000 EGP", "USD 125000"
    let word = |mut w: Vec<char>, back: bool| {
        if back {
            w.reverse();
        }
        MONEY.contains(&w.iter().collect::<String>().to_lowercase().as_str())
    };
    let letters = |c: &&char| c.is_alphabetic() || **c == '₽';
    let paid = |at: usize, c: &str| {
        // Six digits may be written in two groups of three.
        let end = at + c.len() + (bytes.get(at + 3).is_some_and(|c| matches!(c, ' ' | '-')) && c.len() == 6) as usize;
        word(bytes[end..].iter().skip_while(|c| **c == ' ').take_while(letters).copied().collect(), false)
            || word(bytes[..at].iter().rev().skip_while(|c| **c == ' ').take_while(letters).copied().collect(), true)
    };
    cands.retain(|(at, c)| !paid(*at, c));
    // First what is called a code, then what is near the words about codes. Most have six digits.
    let rank = |at: usize, c: &str| {
        let before = &bytes[..at];
        let blank = before.iter().rev().take_while(|c| matches!(c, ' ' | ':')).count();
        let called = said_to_be(&part(before), "") || blank > 0 && hints.iter().any(|h| h.1 + blank == at);
        let far = hints.iter().map(|h| if at >= h.1 { at - h.1 } else { h.0.saturating_sub(at + c.len()) }).min().unwrap_or(0);
        (!called, c.len() != 6, far)
    };
    cands.into_iter().min_by_key(|(at, c)| rank(*at, c)).map(|c| c.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds() {
        assert_eq!(find("Your login code is 482913").as_deref(), Some("482913"));
        assert_eq!(find("482 913 to Twój kod weryfikacyjny").as_deref(), Some("482913"));
        assert_eq!(find("Verification code: 7KQ2XM").as_deref(), Some("7KQ2XM"));
        assert_eq!(find("Kod: 0042. Ważny 10 minut").as_deref(), Some("0042"));
        assert_eq!(find("G-123456 is your Google verification code").as_deref(), Some("123456"));
        for t in [
            "【银行】您的验证码是482913，5分钟内有效，请勿泄露。",
            "驗證碼：482913，請於10分鐘內輸入",
            "認証コードは482913です。10分以内に入力してください",
            "[Web발신] 인증번호 482913 를 입력해 주세요",
            "Ваш код подтверждения: 482913",
            "Váš ověřovací kód je 482913",
            "Doğrulama kodunuz: 482913",
            "Mã xác minh của bạn là 482913",
        ] {
            assert_eq!(find(t).as_deref(), Some("482913"), "{t}");
        }
    }
    /// Letters that take more than one byte must not move the place of the hint.
    #[test]
    fn the_nearest_number_counts() {
        for t in [
            "Zgłoszenie żółć, źródło, świąteczną łączność: kod 482913, nr 771204",
            "🔐🔐🔐🔐🔐 code 482913, ticket 771204",
            "İİİİİİİİİİİİ code 482913, ticket 771204",
            "Ticket 771204: your code is 482913",
        ] {
            assert_eq!(find(t).as_deref(), Some("482913"), "{t}");
        }
    }
    #[test]
    fn a_code_may_look_like_a_year() {
        for t in ["Your verification code is 2024", "Kod: 2024. Ważny 10 minut", "Twój kod to 2024", "Code:2024", "验证码：2024", "認証コードは2024です"] {
            assert_eq!(find(t).as_deref(), Some("2024"), "{t}");
        }
        for t in ["Last login: 2024-12-25", "Login code: 2024-12-25", "New login in 2024", "Verify your account by May 2026", "Your code expires: 2026"] {
            assert_eq!(find(t), None, "{t}");
        }
        assert_eq!(find("Your code is 4821, valid until 2026").as_deref(), Some("4821"));
    }
    #[test]
    fn telephone_numbers_are_no_codes() {
        assert_eq!(find("Your verification code is 48291. Questions? Call 800 555 0199").as_deref(), Some("48291"));
        assert_eq!(find("Twój kod: 7391. Infolinia 801 302 302").as_deref(), Some("7391"));
        assert_eq!(find("Call +1 800-555-0199 if this login was not you"), None);
        // A date after the code does not make it one.
        assert_eq!(find("Login code 482913 24-12-2026 14:30").as_deref(), Some("482913"));
        assert_eq!(find("Login code 482 913, valid until 24.12.2026").as_deref(), Some("482913"));
    }
    #[test]
    fn ignores() {
        for t in ["Meeting at 14:30 in room 204512", "Your code review is ready, 2026", "Kod rabatowy na zakupy za 199,99 zł", "Login from 192.168.1.10", "Order #123456 login to view"] {
            assert_eq!(find(t), None, "{t}");
        }
    }
    #[test]
    fn the_number_called_a_code_wins() {
        for (t, code) in [
            ("Use code 4821 to approve your payment of 125000 EGP", "4821"),
            ("Your code is 48213907. Case 771204", "48213907"),
            ("Login attempt on account 771204. Your code is 482913.", "482913"),
            ("Verify the payment of USD 125000 with 4821", "4821"),
            ("Ihr Sicherheitscode: 482913", "482913"),
        ] {
            assert_eq!(find(t).as_deref(), Some(code), "{t}");
        }
    }
    #[test]
    fn work_and_adverts_are_not_logins() {
        for t in [
            "GitHub\nSam requested your code review on pull request 48213",
            "Code review: PROJ-4821 needs your attention",
            "Carbon footprint report 48213 is ready",
            "Use code SAVE20 for 20% off today",
            "Your promo code: 482913",
            "Visual Studio Code\nBuild 48213 finished",
            "Škoda 48213 is ready for pickup",
            "The program ended with error code 48213",
        ] {
            assert_eq!(find(t), None, "{t}");
        }
    }
    #[test]
    fn arabic() {
        for t in ["رمز التحقق الخاص بك هو 482913", "كود التفعيل: 482913", "رمز التحقق الخاص بك هو ٤٨٢٩١٣"] {
            assert_eq!(find(t).as_deref(), Some("482913"), "{t}");
        }
    }
    #[test]
    fn a_parcel_is_no_login() {
        assert_eq!(find("Order #482913 shipped. Track it with code EG884213"), None);
        assert_eq!(find("Your parcel has shipped. Tracking number and code: 88421377"), None);
        assert_eq!(find("Shipped! Your verification code for the driver is 4821").as_deref(), Some("4821"));
        assert_eq!(find("Track your order: your one-time code is 482913").as_deref(), Some("482913"));
    }
}
