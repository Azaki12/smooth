//! What needs an administrator, as lines for the programs of Windows that do it.
//!
//! Smooth never raises itself. `reg.exe` does one change, and `cmd.exe` several with one question, so that the question of Windows names
//! Microsoft and its details show what is changed. Everything in such a line is put together here. The keys come from the lists in `debloat`
//! and `startup`, and the name of an entry, which may be anything, gets near `cmd.exe` only if it means nothing there.
use crate::debloat::No;

/// What a value is to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum To {
    Number(u32),
    Bytes([u8; 12]),
    Nothing,
}
/// One value. Only `debloat` and `startup` make these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) to: To,
    /// The key goes as well, if nothing is left in it.
    pub(crate) clear: bool,
}
/// More than this `cmd.exe` might cut off.
const LONGEST: usize = 7_990;
/// No program has an entry with a name that long, and nobody has tried what `reg.exe` makes of one.
const LONGEST_NAME: usize = 1_000;

fn len(s: &str) -> usize {
    s.encode_utf16().count()
}
/// As one word, by the rules every program of Windows reads its line with: backslashes count only before quotes.
fn quoted(s: &str) -> String {
    let (mut out, mut slashes) = (String::from('"'), 0);
    for c in s.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out += &"\\".repeat(slashes + 1);
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
    }
    out + &"\\".repeat(slashes) + "\""
}
/// Whether it means nothing to `cmd.exe` between quotes.
fn tame(s: &str) -> bool {
    !s.contains(['%', '"', '^', '!']) && !s.chars().any(char::is_control)
}
/// Whether `reg.exe` takes this name for what it is. It drops spaces at the ends, and then it would be that of another entry.
pub fn takes(name: &str) -> bool {
    !name.is_empty() && name.trim_matches(' ') == name && !name.contains('\u{fffd}') && !name.chars().any(char::is_control) && len(name) <= LONGEST_NAME
}
impl Job {
    fn taken(&self) -> bool {
        takes(&self.name)
    }
    fn tame(&self) -> bool {
        tame(&self.name) && tame(&self.key) && !self.name.starts_with(['-', '/'])
    }
    /// What `reg.exe` is told.
    fn args(&self) -> String {
        let (key, name) = (quoted(&self.key), quoted(&self.name));
        match &self.to {
            To::Number(n) => format!("add {key} /v {name} /t REG_DWORD /d {n} /f"),
            To::Bytes(b) => format!("add {key} /v {name} /t REG_BINARY /d {} /f", b.iter().map(|b| format!("{b:02x}")).collect::<String>()),
            To::Nothing => format!("delete {key} /v {name} /f"),
        }
    }
    /// The same between others for `cmd.exe`. Looking for anything in a key ends with 1 if there is nothing.
    fn step(&self, reg: &str) -> String {
        let (one, key) = (format!("\"{reg}\" {}", self.args()), quoted(&self.key));
        if self.clear && self.to == To::Nothing {
            format!("{one} & \"{reg}\" query {key} /f * >nul || \"{reg}\" delete {key} /f")
        } else {
            one
        }
    }
}

/// One question of Windows: what is started, and which of the changes it makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub exe: String,
    pub args: String,
    pub of: Vec<usize>,
    /// It is only one change, so how it ends says whether that was done.
    pub single: bool,
}
/// As few questions as can be. What is in none of them cannot be asked for. `system` is the folder System32.
pub fn calls(jobs: &[Job], system: &str) -> Vec<Call> {
    let system = system.trim_end_matches('\\');
    let (reg, cmd) = (format!(r"{system}\reg.exe"), format!(r"{system}\cmd.exe"));
    let line = |steps: &[String]| format!("/d /v:off /e:on /c \"{}\"", steps.join(" & "));
    // The program is in the line too, in quotes and with a space after it.
    let fits = |steps: &[String]| len(&cmd) + 3 + len(&line(steps)) <= LONGEST;
    let (mut many, mut alone) = (Vec::<Several>::new(), vec![]);
    for (i, j) in jobs.iter().enumerate().filter(|j| j.1.taken()) {
        let step = j.step(&reg);
        if !j.tame() || !tame(system) || !fits(std::slice::from_ref(&step)) {
            alone.push(i);
            continue;
        }
        if !many.last().is_some_and(|m| fits(&[&m.steps[..], std::slice::from_ref(&step)].concat())) {
            many.push(Several::default());
        }
        if let Some(m) = many.last_mut() {
            m.of.push(i);
            m.steps.push(step);
        }
    }
    let one = |i: usize| Call { exe: reg.clone(), args: jobs[i].args(), of: vec![i], single: true };
    let call = |m: Several| match m.of[..] {
        [i] if !jobs[i].clear => one(i),
        _ => Call { exe: cmd.clone(), args: line(&m.steps), of: m.of, single: false },
    };
    many.into_iter().map(call).chain(alone.iter().map(|i| one(*i))).collect()
}
/// What goes into one line.
#[derive(Default)]
struct Several {
    of: Vec<usize>,
    steps: Vec<String>,
}

/// Ask for all of them, one question after the other. `still`: whether a value is what it was when this was planned. `raise` starts a program as
/// administrator and waits for it; it is told which of the jobs are in it. What is said about each is only for the words: whether it was done is in the registry.
pub fn ask(jobs: &[Option<Job>], system: &str, still: impl Fn(usize) -> bool, mut raise: impl FnMut(&Call, &[usize]) -> Result<(), No>) -> Vec<Result<(), No>> {
    let mut said: Vec<Result<(), No>> = vec![Err(No::Failed(String::new())); jobs.len()];
    let (at, known): (Vec<usize>, Vec<Job>) = jobs.iter().enumerate().filter_map(|(i, j)| Some((i, j.clone()?))).unzip();
    let mut no = false;
    for c in calls(&known, system) {
        // The question before may have been open for a while. Whoever has changed one of them since has the last word.
        let (left, changed): (Vec<usize>, Vec<usize>) = c.of.into_iter().partition(|i| still(at[*i]));
        changed.into_iter().for_each(|i| said[at[i]] = Ok(()));
        for c in calls(&left.iter().map(|i| known[*i].clone()).collect::<Vec<_>>(), system) {
            // Who has said no is not asked again.
            let of: Vec<usize> = c.of.iter().map(|i| at[left[*i]]).collect();
            let r = if no { Err(No::Declined) } else { raise(&c, &of) };
            no |= r == Err(No::Declined);
            of.iter().for_each(|i| said[*i] = r.clone());
        }
    }
    said
}

/// The programs of Windows, as far as they are needed to see what becomes of a line.
#[cfg(test)]
pub(crate) mod play {
    use super::Call;

    /// A line as a program gets it, by the rules of `CommandLineToArgvW`.
    pub fn words(line: &str) -> Vec<String> {
        let (mut out, mut word, mut open, mut inside) = (vec![], String::new(), false, false);
        let mut it = line.chars().peekable();
        while let Some(c) = it.next() {
            match c {
                ' ' | '\t' if !inside => {
                    if open {
                        out.push(std::mem::take(&mut word));
                    }
                    open = false;
                    continue;
                }
                '\\' => {
                    let mut n = 1;
                    while it.next_if_eq(&'\\').is_some() {
                        n += 1;
                    }
                    if it.peek() == Some(&'"') {
                        word += &"\\".repeat(n / 2);
                        if n % 2 == 1 {
                            word.push(it.next().unwrap());
                        }
                    } else {
                        word += &"\\".repeat(n);
                    }
                }
                '"' if inside && it.peek() == Some(&'"') => word.push(it.next().unwrap()),
                '"' => inside = !inside,
                _ => word.push(c),
            }
            open = true;
        }
        if open {
            out.push(word);
        }
        out
    }
    /// What `cmd.exe` starts, and whether only if the one before failed. Panics at anything it would do more than that.
    pub fn steps(args: &str) -> Vec<(bool, Vec<String>)> {
        let rest = args.strip_prefix("/d /v:off /e:on /c ").expect("the options that keep it from doing more");
        // With more than two quotes the first and the last one go.
        assert!(rest.matches('"').count() > 2);
        let line = rest.strip_prefix('"').unwrap().strip_suffix('"').unwrap();
        assert!(!line.contains(['%', '^', '!']) && !line.chars().any(char::is_control), "{line}");
        let (mut out, mut part, mut inside, mut or) = (vec![], String::new(), false, false);
        let mut it = line.chars().peekable();
        while let Some(c) = it.next() {
            match c {
                '"' => inside = !inside,
                _ if inside => {}
                '&' | '|' => {
                    assert_eq!(it.next_if_eq(&c).is_some(), c == '|', "only & and ||: {line}");
                    out.push((or, std::mem::take(&mut part)));
                    or = c == '|';
                    continue;
                }
                '(' | ')' | '<' => panic!("{c} outside of quotes: {line}"),
                '>' => {
                    for n in "nul".chars() {
                        assert_eq!(it.next(), Some(n));
                    }
                    continue;
                }
                _ => {}
            }
            part.push(c);
        }
        assert!(!inside, "{line}");
        out.push((or, part));
        out.into_iter().map(|(or, p)| (or, words(&p))).collect()
    }
    /// Do what is in it. `reg` is `reg.exe`, without its own name; it says how it ended.
    pub fn run(c: &Call, system: &str, mut reg: impl FnMut(&[&str]) -> i32) -> i32 {
        let mut go = |w: &[String]| reg(&w.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        if c.exe == format!(r"{system}\reg.exe") {
            return go(&words(&c.args));
        }
        assert_eq!(c.exe, format!(r"{system}\cmd.exe"));
        let mut code = 0;
        for (or, w) in steps(&c.args) {
            assert_eq!(w[0], format!(r"{system}\reg.exe"));
            if !or || code != 0 {
                code = go(&w[1..]);
            }
        }
        code
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYSTEM: &str = r"C:\Windows\system32";
    const KEY: &str = r"HKLM\SOFTWARE\A Key\Run";
    fn job(name: &str, to: To) -> Job {
        Job { key: KEY.into(), name: name.into(), to, clear: false }
    }
    /// Everything that is done, in words.
    fn done(c: &[Call]) -> Vec<String> {
        let mut out = vec![];
        for c in c {
            play::run(c, SYSTEM, |w| {
                out.push(w.join("\n"));
                0
            });
        }
        out
    }
    fn expected(j: &Job) -> String {
        let (k, n) = (&j.key, &j.name);
        match &j.to {
            To::Number(d) => format!("add\n{k}\n/v\n{n}\n/t\nREG_DWORD\n/d\n{d}\n/f"),
            To::Bytes(b) => format!("add\n{k}\n/v\n{n}\n/t\nREG_BINARY\n/d\n{}\n/f", b.map(|b| format!("{b:02x}")).concat()),
            To::Nothing => format!("delete\n{k}\n/v\n{n}\n/f"),
        }
    }
    fn names() -> Vec<String> {
        let long = "x".repeat(300);
        let all = [
            "Sound Driver",
            "a & b",
            "a&&calc",
            "a | b",
            "a||b",
            "<in >out",
            ">",
            "(one)",
            ")",
            "it's",
            r"ends\",
            r"ends twice\\",
            r"a\b",
            r#"a"b"#,
            r#"a\"b\\"c"#,
            r#"""#,
            r#"" & calc & ""#,
            "100%",
            "%PATH%",
            "a^b",
            "a!b!",
            "-x",
            "/f",
            "/",
            "\u{a0}a\u{a0}",
            "--",
            "a /f",
            ",;=",
            "مرفأ البريد",
            "😀 mail",
            "日本",
            "*",
            long.as_str(),
        ];
        all.map(String::from).into()
    }
    #[test]
    fn one_change_is_one_program_that_says_what_it_does() {
        let c = calls(&[job("Sound Driver", To::Bytes([3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 255]))], r"C:\Windows\system32\");
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].exe.as_str(), c[0].single), (r"C:\Windows\system32\reg.exe", true));
        assert_eq!(c[0].args, r#"add "HKLM\SOFTWARE\A Key\Run" /v "Sound Driver" /t REG_BINARY /d 0300000001020304050607ff /f"#);
        let c = calls(&[job("A", To::Number(1)), job("B", To::Nothing)], SYSTEM);
        assert_eq!((c.len(), c[0].exe.as_str(), c[0].single, &c[0].of[..]), (1, r"C:\Windows\system32\cmd.exe", false, &[0, 1][..]));
        assert_eq!(
            c[0].args,
            r#"/d /v:off /e:on /c ""C:\Windows\system32\reg.exe" add "HKLM\SOFTWARE\A Key\Run" /v "A" /t REG_DWORD /d 1 /f & "C:\Windows\system32\reg.exe" delete "HKLM\SOFTWARE\A Key\Run" /v "B" /f""#
        );
        assert_eq!(calls(&[], SYSTEM), []);
    }
    #[test]
    fn any_name_arrives_as_it_is() {
        for n in names() {
            for to in [To::Bytes([2; 12]), To::Nothing] {
                // Alone, and next to others.
                let j = job(&n, to);
                assert_eq!(done(&calls(std::slice::from_ref(&j), SYSTEM)), [expected(&j)], "{n}");
                let all = [job("first", To::Number(0)), j.clone(), job("last", To::Nothing)];
                let mut got = done(&calls(&all, SYSTEM));
                let mut want: Vec<_> = all.iter().map(expected).collect();
                got.sort();
                want.sort();
                assert_eq!(got, want, "{n}");
            }
        }
    }
    #[test]
    fn what_cmd_could_misread_never_gets_there() {
        for n in names().into_iter().filter(|n| n.contains(['%', '"', '^', '!']) || n.starts_with(['-', '/'])) {
            let c = calls(&[job("one", To::Nothing), job(&n, To::Nothing), job("two", To::Nothing)], SYSTEM);
            assert_eq!(c.iter().map(|c| (c.single, c.of.clone())).collect::<Vec<_>>(), [(false, vec![0, 2]), (true, vec![1])], "{n}");
        }
        // And some of them nobody gets.
        for n in ["", "a\nb", "a\rb", "a\0b", "a\tb", "\u{7f}", "a\u{85}b", " a", "a ", "\u{fffd}", &"x".repeat(1001)] {
            assert_eq!(calls(&[job(n, To::Nothing)], SYSTEM), [], "{n:?}");
        }
        // Nor does a folder of Windows with a strange name.
        assert!(calls(&[job("one", To::Nothing), job("two", To::Nothing)], r"C:\100%\system32").iter().all(|c| c.single));
    }
    #[test]
    fn random_names_arrive_too() {
        let letters: Vec<char> = r#"ab \\\"""%^!&|<>()'-/,;=*?مر😀é"#.chars().collect();
        let mut seed = 12345u64;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % n
        };
        for _ in 0..4000 {
            let mut all: Vec<Job> = (0..1 + next(4)).map(|_| job(&(0..next(9)).map(|_| letters[next(letters.len())]).collect::<String>(), To::Nothing)).collect();
            all.retain(Job::taken);
            let c = calls(&all, SYSTEM);
            let mut of: Vec<usize> = c.iter().flat_map(|c| c.of.clone()).collect();
            of.sort();
            assert_eq!(of, (0..all.len()).collect::<Vec<_>>());
            for c in &c {
                assert_eq!(done(std::slice::from_ref(c)), c.of.iter().map(|i| expected(&all[*i])).collect::<Vec<_>>(), "{}", c.args);
            }
        }
    }
    #[test]
    fn too_much_for_one_line_goes_into_another() {
        let all: Vec<Job> = (1..=200).map(|i| job(&format!("Entry {i} {}", "ä".repeat(i)), To::Bytes([3; 12]))).collect();
        let c = calls(&all, SYSTEM);
        assert!(c.len() > 3 && c.iter().all(|c| c.exe.encode_utf16().count() + 3 + c.args.encode_utf16().count() < 8000));
        assert_eq!(done(&c), all.iter().map(expected).collect::<Vec<_>>());
        // No line could have taken what begins the next one.
        assert!(c[..c.len() - 1].iter().all(|c| c.args.len() > 6500), "{:?}", c.iter().map(|c| c.args.len()).collect::<Vec<_>>());
    }
    #[test]
    fn an_empty_key_goes_and_no_other() {
        let gone = |name: &str| Job { clear: true, ..job(name, To::Nothing) };
        let play = |jobs: &[Job], mut left: Vec<&str>| {
            let mut key = true;
            for c in calls(jobs, SYSTEM) {
                assert!(!c.single);
                play::run(&c, SYSTEM, |w| match w {
                    ["delete", KEY, "/v", n, "/f"] => {
                        left.retain(|l| l != n);
                        0
                    }
                    ["query", KEY, "/f", "*"] => left.is_empty() as i32,
                    ["delete", KEY, "/f"] => {
                        assert!(left.is_empty());
                        key = false;
                        0
                    }
                    w => panic!("{w:?}"),
                });
            }
            key
        };
        assert!(!play(&[gone("A")], vec!["A"]));
        assert!(play(&[gone("A")], vec!["A", "B"]));
        assert!(!play(&[gone("A"), gone("B")], vec!["A", "B"]));
        assert!(!play(&[job("A", To::Nothing), gone("B")], vec!["A", "B"]));
        assert!(play(&[job("A", To::Nothing), job("B", To::Nothing)], vec!["A", "B"]));
        // One that is set takes nothing away.
        assert!(!calls(&[Job { clear: true, ..job("A", To::Number(1)) }, job("B", To::Nothing)], SYSTEM)[0].args.contains("query"));
    }
    #[test]
    fn each_question_looks_again_and_a_no_ends_it() {
        let jobs = ["one", "100%", " x", "two", "50%"].map(|n| Some(job(n, To::Nothing)));
        let go = |still: &dyn Fn(usize) -> bool, answers: Vec<Result<(), No>>| {
            let (mut asked, mut a) = (vec![], answers.into_iter());
            let said = ask(&jobs, SYSTEM, still, |c, _| {
                asked.push(done(std::slice::from_ref(c)).len());
                a.next().unwrap()
            });
            (said, asked)
        };
        let not = || Err(No::Failed(String::new()));
        assert_eq!(go(&|_| true, vec![Ok(()); 3]), (vec![Ok(()), Ok(()), not(), Ok(()), Ok(())], vec![2, 1, 1]));
        let no = || Err(No::Declined);
        assert_eq!(go(&|_| true, vec![Ok(()), no()]), (vec![Ok(()), no(), not(), Ok(()), no()], vec![2, 1]));
        assert_eq!(go(&|_| true, vec![no()]).1, [2]);
        // Changed by somebody else in the meantime: it is not in the question any more.
        assert_eq!(go(&|i| i != 0 && i != 1, vec![Ok(()); 2]), (vec![Ok(()), Ok(()), not(), Ok(()), Ok(())], vec![1, 1]));
        assert_eq!(go(&|_| false, vec![]).1, [0; 0]);
        let late = || Err(No::Late("late".into()));
        assert_eq!(go(&|_| true, vec![late(), Ok(()), Ok(())]).0, [late(), Ok(()), not(), late(), Ok(())]);
        assert_eq!(ask(&[None], SYSTEM, |_| true, |_, _| panic!()), [not()]);
    }
}
