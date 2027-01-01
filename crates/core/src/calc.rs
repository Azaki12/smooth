//! The calculator inside search: `2*(3+4)`, `sqrt(2)`, `15% of 80`.

/// `comma`: the user writes decimals with one, so `1,500` is one and a half and `1.500` is fifteen hundred. For everybody else it is the other way round.
pub fn eval(src: &str, comma: bool) -> Option<f64> {
    // Arabic has signs of its own for decimals and thousands.
    let s: String = src.trim().trim_end_matches('=').chars().filter(|c| *c != '٬').map(|c| if c == '٫' { ['.', ','][comma as usize] } else { crate::quickadd::digit(c) }).collect();
    let s = s.as_str();
    let s = if comma { ungroup(s, '.', ',') } else { ungroup(s, ',', '.') };
    let s = s.replace(',', ".").replace('×', "*").replace('÷', "/").replace(" of ", "*").replace(" z ", "*").replace(" من ", "*").replace('٪', "%");
    if !s.chars().any(|c| c.is_ascii_digit()) && !s.contains("pi") {
        return None;
    }
    if s.contains('~') {
        return None;
    }
    let s = times(&s).replace(" mod ", "~");
    let whole: String = s.split_whitespace().collect();
    // A bare number is not a calculation.
    if whole.parse::<f64>().is_ok() || !spaced(&s) {
        return None;
    }
    let mut p = P { c: whole.chars().collect(), i: 0, depth: 0 };
    let v = p.sum()?;
    (p.i == p.c.len() && v.is_finite()).then_some(v)
}

/// `5 x 6`: between two numbers it is no letter. `0x10` is something else.
fn times(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let sign = |i: usize| {
        let before = c[..i].iter().rev().skip_while(|c| c.is_whitespace()).collect::<Vec<_>>();
        let after = c[i + 1..].iter().find(|c| !c.is_whitespace());
        let hex = i > 0 && c[i - 1] == '0' && !before.get(1).is_some_and(|c| c.is_ascii_digit() || **c == '.');
        before.first().is_some_and(|c| c.is_ascii_digit() || matches!(c, ')' | '%')) && after.is_some_and(|c| c.is_ascii_digit() || matches!(c, '(' | '.')) && !hex
    };
    c.iter().enumerate().map(|(i, x)| if matches!(x, 'x' | 'X') && sign(i) { '*' } else { *x }).collect()
}

/// `5,000` → `5000`. What is not grouped in thousands stays as it is: `1,5`, `0,500`.
fn ungroup(s: &str, sign: char, point: char) -> String {
    let number = |c: char| c.is_ascii_digit() || matches!(c, ',' | '.');
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find(number) {
        let (before, from) = rest.split_at(at);
        let (n, after) = from.split_at(from.find(|c| !number(c)).unwrap_or(from.len()));
        let whole = n.split(point).next().unwrap_or("");
        let groups: Vec<&str> = whole.split(sign).collect();
        let grouped = match groups[..] {
            [first, ref more @ ..] => !more.is_empty() && (1..=3).contains(&first.len()) && !first.starts_with('0') && more.iter().all(|g| g.len() == 3),
            _ => false,
        };
        out += before;
        out += &if grouped { whole.replace(sign, "") + &n[whole.len()..] } else { n.to_string() };
        rest = after;
    }
    out + rest
}

/// Between two digits a space can only part thousands: `10 000`, but not `2 3`.
fn spaced(s: &str) -> bool {
    let other = |c: char| !c.is_ascii_digit() && c != '.';
    let words: Vec<&str> = s.split_whitespace().collect();
    words.windows(2).all(|w| {
        let (a, b) = (w[0].rsplit(other).next().unwrap_or(""), w[1].split(other).next().unwrap_or(""));
        a.is_empty() || b.is_empty() || a.len() <= 3 && !a.contains('.') && b.split('.').next().is_some_and(|b| b.len() == 3)
    })
}

/// Written as `eval` reads it, so that a result can be used in the next one.
pub fn show(v: f64, comma: bool) -> String {
    let s = plain(v);
    if comma {
        s.replace('.', ",")
    } else {
        s
    }
}
fn plain(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    // A number of this kind has some 15 good digits. Whatever is behind them is noise.
    let short = |s: &str| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.to_string() };
    let sized = format!("{v:.14e}");
    let (digits, power) = sized.split_once('e').unwrap_or((&sized, "0"));
    let power: i32 = power.parse().unwrap_or(0);
    if v != 0.0 && power < -9 {
        return format!("{}e{power}", short(digits));
    }
    let s = short(&format!("{v:.*}", (14 - power).clamp(0, 10) as usize));
    // What rounds away to nothing has no sign either: `1-0.9-0.1` is a hair below zero.
    if s == "-0" {
        "0".into()
    } else {
        s
    }
}

/// Pi has more digits than fit, so its sine is nearly nothing instead of nothing.
fn zero(result: f64, of: f64) -> f64 {
    if result.abs() < 1e-15 * of.abs() {
        0.0
    } else {
        result
    }
}

struct P {
    c: Vec<char>,
    i: usize,
    depth: u32,
}

impl P {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn eat(&mut self, c: char) -> bool {
        let ok = self.peek() == Some(c);
        self.i += ok as usize;
        ok
    }
    fn sum(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 64 {
            return None;
        }
        let from = self.i;
        let mut v = self.product()?;
        // `10% + 5%` is a sum of two shares, `200 + 10%` is a tenth more.
        let share = self.percentage(from);
        loop {
            let sign = match self.peek() {
                Some('+') => 1.0,
                Some('-') => -1.0,
                _ => {
                    self.depth -= 1;
                    return Some(v);
                }
            };
            self.i += 1;
            let from = self.i;
            let mut by = sign * self.product()?;
            if !share && self.percentage(from) {
                by *= v;
            }
            let was = v.abs().max(by.abs());
            v += by;
            // What two numbers of that size cannot tell apart is nothing: `0.3-0.1-0.2`.
            if v.abs() < was * 1e-15 {
                v = 0.0;
            }
        }
    }
    /// Is what was read since then a percentage and nothing else?
    fn percentage(&self, from: usize) -> bool {
        let mut open = 0;
        let part = &self.c[from..self.i];
        let alone = part.iter().enumerate().all(|(i, c)| {
            open += (*c == '(') as i32 - (*c == ')') as i32;
            open > 1 || open == 1 && *c != '(' || !(matches!(c, '*' | '/' | '^' | '~') || *c == '(' && i > 0 && !matches!(part[i - 1], '+' | '-'))
        });
        alone && part.last() == Some(&'%')
    }
    fn product(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        loop {
            if self.eat('*') {
                v *= self.unary()?
            } else if self.eat('/') {
                v /= self.unary()?
            } else if self.eat('~') {
                v = v.rem_euclid(self.unary()?)
            } else if self.peek() == Some('(') {
                v *= self.unary()?
            } else {
                return Some(v);
            }
        }
    }
    fn unary(&mut self) -> Option<f64> {
        let mut neg = false;
        while let Some(c @ ('-' | '+')) = self.peek() {
            neg ^= c == '-';
            self.i += 1;
        }
        let v = self.power()?;
        Some(if neg { -v } else { v })
    }
    fn power(&mut self) -> Option<f64> {
        let mut b = self.atom()?;
        while self.eat('%') {
            b /= 100.0;
        }
        if self.eat('^') {
            self.depth += 1;
            if self.depth > 64 {
                return None;
            }
            b = b.powf(self.unary()?);
            self.depth -= 1;
        }
        Some(b)
    }
    fn atom(&mut self) -> Option<f64> {
        if self.eat('(') {
            let v = self.sum()?;
            return self.eat(')').then_some(v);
        }
        let s = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
            self.i += 1;
        }
        if self.i > s {
            // `1e3`
            let sign = matches!(self.c.get(self.i + 1), Some('+' | '-')) as usize;
            if matches!(self.peek(), Some('e' | 'E')) && self.c.get(self.i + 1 + sign).is_some_and(char::is_ascii_digit) {
                self.i += 1 + sign;
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.i += 1;
                }
            }
            return self.c[s..self.i].iter().collect::<String>().parse().ok();
        }
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        let name: String = self.c[s..self.i].iter().collect();
        match name.as_str() {
            "pi" => return Some(std::f64::consts::PI),
            "e" => return Some(std::f64::consts::E),
            _ => {}
        }
        if !self.eat('(') {
            return None;
        }
        let v = self.sum()?;
        if !self.eat(')') {
            return None;
        }
        Some(match name.as_str() {
            "sqrt" => v.sqrt(),
            "sin" => zero(v.sin(), v),
            "cos" => zero(v.cos(), v),
            "tan" => zero(v.tan(), v),
            "ln" => v.ln(),
            "log" => v.log10(),
            "abs" => v.abs(),
            "round" => v.round(),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_result_can_be_used_again() {
        for comma in [false, true] {
            for (sum, twice) in [("1/8", 0.25), ("98760/8/1000", 24.69), ("5/2", 5.0), ("2*500", 2000.0)] {
                let s = super::show(super::eval(sum, comma).unwrap(), comma);
                assert_eq!(super::eval(&format!("{s}*2"), comma), Some(twice), "{s}");
            }
        }
        assert_eq!(super::show(12.345, true), "12,345");
    }
    use super::*;
    #[test]
    fn works() {
        let ok = |s: &str, v: &str| assert_eq!(eval(s, false).map(plain).as_deref(), Some(v), "{s}");
        ok("2*(3+4)", "14");
        ok("2+3*4-1", "13");
        ok("-2^2", "-4");
        ok("15% of 80", "12");
        ok("1,5 * 2", "3");
        ok("0.1+0.2", "0.3");
        ok("sqrt(2)*10", "14.1421356237");
        ok("2(3)", "6");
        for bad in ["42", "disc", "3+", "1/0", "c++", "2026-", "x64"] {
            assert_eq!(eval(bad, false), None, "{bad}");
        }
        assert_eq!(eval(&"(".repeat(100_000), false), None);
        assert_eq!(eval(&"2^".repeat(100_000), false), None);
        ok("2^3^2", "512");
        ok("1-0.9-0.1", "0");
        ok("-sin(pi)", "0");
        ok("10 000 * 2", "20000");
        ok("1 000 000.5+1", "1000001.5");
        ok(" 2 * ( 3 + 4 ) ", "14");
        for bad in ["7 11", "2026 12", "10 000", "2 3*4", "4*2 3", "1.5 000+1", "1000 000+1"] {
            assert_eq!(eval(bad, false), None, "{bad}");
        }
    }
    #[test]
    fn commas() {
        for (s, point, comma) in [
            ("5,000+500", "5500", "505"),
            ("1,234.56*2", "2469.12", ""),
            ("1,000,000+1", "1000001", ""),
            ("1,00,000+1", "", ""),
            ("(2,000+1)*1,000", "2001000", "3"),
            ("1,5 * 2", "3", "3"),
            ("0,500*2", "1", "1"),
            ("1,5000*2", "3", "3"),
            ("1.234,500*2", "", "2469"),
            ("2.500*2", "5", "5000"),
            ("1.000+1", "2", "1001"),
            ("1.000.000/2", "", "500000"),
            ("1.000,5+1", "", "1001.5"),
            ("1.5*2", "3", "3"),
            ("0.500*2", "1", "1"),
            ("1.5000*2", "3", "3"),
            ("1000.500*2", "2001", "2001"),
            ("1.00.000+1", "", ""),
            (",500*2", "1", "1"),
        ] {
            assert_eq!(eval(s, false).map(plain).unwrap_or_default(), point, "{s}");
            assert_eq!(eval(s, true).map(plain).unwrap_or_default(), comma, "{s} where decimals have a comma");
        }
    }
    #[test]
    fn no_noise_in_the_last_places() {
        let s = |q: &str| eval(q, false).map(plain).unwrap();
        for (q, v) in [
            ("1234567.89*2", "2469135.78"),
            ("1000000.1*3", "3000000.3"),
            ("10^-12", "1e-12"),
            ("1.5*10^-12", "1.5e-12"),
            ("-(10^-12)", "-1e-12"),
            ("1/3", "0.3333333333"),
            ("0.3-0.1-0.2", "0"),
            ("10^20", "100000000000000000000"),
        ] {
            assert_eq!(s(q), v, "{q}");
        }
    }
    #[test]
    fn a_percentage_is_of_what_it_is_added_to() {
        let s = |q: &str| eval(q, false).map(plain).unwrap();
        for (q, v) in [("200+10%", "220"), ("200-10%", "180"), ("200*10%", "20"), ("100+50+10%", "165"), ("200+10% of 50", "205"), ("10%+5%", "0.15"), ("(100+10%)*2", "220"), ("200+10%*3", "200.3")] {
            assert_eq!(s(q), v, "{q}");
        }
    }
    #[test]
    fn arabic_signs() {
        let is = |s: &str| eval(s, false).map(plain).unwrap_or_default();
        for (s, v) in [("٣٫٥+١", "4.5"), ("١٬٠٠٠+١", "1001"), ("١٫٥٠٠*٢", "3"), ("15% من 200", "30"), ("٢٠٪ من ٥٠", "10")] {
            assert_eq!((is(s).as_str(), eval(s, true).map(plain).as_deref()), (v, Some(v)), "{s}");
        }
    }
    #[test]
    fn signs_as_people_type_them() {
        let is = |s: &str| eval(s, false).map(plain).unwrap_or_default();
        for (s, v) in [("5 x 6", "30"), ("5x6", "30"), ("(2+1) X 3", "9"), ("10 mod 3", "1"), ("2+10 mod 4", "4"), ("1e3+1", "1001"), ("2.5e-1*4", "1")] {
            assert_eq!(is(s), v, "{s}");
        }
        for bad in ["1e3", "0x10", "x64", "5 x", "x 5", "10 mod 0", "10~3", "iphone 5 x case"] {
            assert_eq!(is(bad), "", "{bad}");
        }
    }
}
