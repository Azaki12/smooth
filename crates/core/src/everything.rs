//! How to talk to Everything by voidtools, as its documentation of the IPC and the header in its SDK describe it: the bytes of a question, and reading the answer.
//! The answer comes from another program. Anything in it that is not as it should be makes all of it worthless.
use crate::files::Hit;

/// The window to talk to. It is there whenever the program runs.
pub const WINDOW: &str = "EVERYTHING_TASKBAR_NOTIFICATION";
/// What can be asked with `WM_USER`: the three parts of the version, and whether its list is loaded. Until then every search finds nothing.
pub const VERSION: [usize; 3] = [0, 1, 2];
pub const LOADED: usize = 401;
/// What a question is marked with, in Unicode. There since 1.4.1.
pub const QUESTION: usize = 18;
/// As many as can be asked for.
pub const MOST: u32 = 500;

/// Whether a program may be told what is typed. Anybody can give a window that name, also a page or an app that Windows keeps away from everything.
/// `level` is the number Windows has for that: ordinary programs are at 0x2000.
pub fn may_know(level: u32, container: bool) -> bool {
    level >= 0x2000 && !container
}

const NAME_AND_PATH: u32 = 3;
const NEWEST_FIRST: u32 = 14;
const FOLDER: u32 = 1;
const DISK: u32 = 2;
/// The longest a path can be in Windows.
const LONGEST: usize = 32_767;

/// `window` gets the answer, which is marked with `id`.
pub fn question(window: u32, id: u32, max: u32, text: &str) -> Vec<u8> {
    let head = [window, id, 0, 0, max.min(MOST), NAME_AND_PATH, NEWEST_FIRST];
    let text = text.encode_utf16().filter(|c| *c != 0).chain([0]).flat_map(u16::to_le_bytes);
    head.iter().flat_map(|n| n.to_le_bytes()).chain(text).collect()
}

/// What was found, when at most `max` were asked for.
pub fn answer(b: &[u8], max: u32) -> Option<Vec<Hit>> {
    // All that were found, how many of them are here, from which one on, what is said about each, and their order.
    let [_, n, from, says, _] = [0, 4, 8, 12, 16].map(|at| number(b, at));
    let n = n?;
    if n > max.min(MOST) || from? != 0 || says? != NAME_AND_PATH || number(b, 16).is_none() {
        return None;
    }
    let mut out = vec![];
    for i in 0..n as usize {
        let at = 20 + i * 8;
        let (flags, data) = (number(b, at)?, number(b, at + 4)? as usize);
        if data < 20 + n as usize * 8 {
            return None;
        }
        let (name, next) = text(b, data)?;
        let (dir, _) = text(b, next)?;
        // A disk is no file, and a name that is no text cannot be opened by it.
        let (false, Some(name), Some(dir)) = (flags & DISK != 0, name, dir) else { continue };
        if name.is_empty() || name.contains('\\') || dir.is_empty() {
            continue;
        }
        out.push(Hit { path: format!("{}\\{name}", dir.trim_end_matches('\\')), name, folder: flags & FOLDER != 0 });
    }
    Some(out)
}
fn number(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}
/// A length, that many letters, and a zero. The text, and where it ends.
fn text(b: &[u8], at: usize) -> Option<(Option<String>, usize)> {
    let n = number(b, at)? as usize;
    if n > LONGEST {
        return None;
    }
    let end = at + 4 + n * 2;
    let s: Vec<u16> = b.get(at + 4..end + 2)?.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    if s.iter().position(|c| *c == 0) != Some(n) {
        return None;
    }
    Some((String::from_utf16(&s[..n]).ok(), end + 2))
}

/// The answer a real one would give, for tests.
pub fn example(items: &[(u32, &str, &str)]) -> Vec<u8> {
    let mut list: Vec<u32> = vec![items.len() as u32, items.len() as u32, 0, NAME_AND_PATH, NEWEST_FIRST];
    let (start, mut data) = (20 + items.len() * 8, vec![]);
    for (flags, name, dir) in items {
        list.extend([*flags, (start + data.len()) as u32]);
        for s in [name, dir] {
            let s: Vec<u16> = s.encode_utf16().collect();
            data.extend((s.len() as u32).to_le_bytes());
            data.extend(s.iter().chain(&[0]).flat_map(|c| c.to_le_bytes()));
        }
    }
    list.iter().flat_map(|n| n.to_le_bytes()).chain(data).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nothing_typed_goes_to_a_program_with_fewer_rights() {
        assert!(may_know(0x2000, false) && may_know(0x3000, false));
        assert!(!may_know(0x1000, false) && !may_know(0, false) && !may_know(0x2000, true) && !may_know(0x1000, true));
    }

    fn good() -> Vec<u8> {
        example(&[(0, "plan.txt", r"C:\Users\Ada"), (1, "Pläne 计划", "D:"), (2, "C:", "")])
    }
    fn put(b: &mut [u8], at: usize, n: u32) {
        b[at..at + 4].copy_from_slice(&n.to_le_bytes());
    }

    #[test]
    fn the_bytes_of_a_question() {
        let b = question(0x1234, 7, 32, "aü\0");
        let head: Vec<u32> = (0..7).map(|i| number(&b, i * 4).unwrap()).collect();
        assert_eq!(head, [0x1234, 7, 0, 0, 32, 3, 14]);
        assert_eq!(b[28..], [0x61, 0, 0xfc, 0, 0, 0]);
        assert_eq!(number(&question(1, 1, u32::MAX, ""), 16), Some(MOST), "never all there is");
    }
    #[test]
    fn a_good_answer() {
        let v = answer(&good(), 32).unwrap();
        assert_eq!(v, [Hit { name: "plan.txt".into(), path: r"C:\Users\Ada\plan.txt".into(), folder: false }, Hit { name: "Pläne 计划".into(), path: r"D:\Pläne 计划".into(), folder: true }]);
        assert_eq!(answer(&example(&[]), 32), Some(vec![]));
        assert_eq!(answer(&example(&[(0, "a", r"D:\")]), 1).unwrap()[0].path, r"D:\a");
    }
    #[test]
    fn a_cut_off_answer_is_none() {
        let b = good();
        for n in 0..b.len() {
            assert_eq!(answer(&b[..n], 32), None, "{n}");
        }
    }
    #[test]
    fn a_damaged_answer_is_none() {
        let broken = |at: usize, n: u32| {
            let mut b = good();
            put(&mut b, at, n);
            answer(&b, 32)
        };
        let first = 20 + 3 * 8;
        // How many, from where, what of them, where the first one is, and how long its name is.
        for (at, n) in [(4, 33), (4, 4), (4, u32::MAX), (8, 1), (12, 1), (12, 7), (24, 0), (24, 20), (24, u32::MAX), (24, u32::MAX - 3), (first, 7), (first, 9), (first, 32_768), (first, u32::MAX)] {
            assert_eq!(broken(at, n), None, "{n} at {at}");
        }
        assert_eq!(answer(&good(), 2), None, "more than asked for");
        // Another order than the one asked for is allowed.
        assert!(broken(16, 1).is_some() && broken(0, 99).is_some());
    }
    /// Whatever the bytes are, it ends, and without a fall.
    #[test]
    fn nonsense_does_no_harm() {
        let mut x = 7u32;
        for _ in 0..20_000 {
            let mut b = good();
            for _ in 0..3 {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let at = (x >> 8) as usize % b.len();
                b[at] = x as u8;
            }
            let _ = answer(&b, 32);
        }
    }
    #[test]
    fn a_name_that_is_no_text_is_left_out() {
        let mut b = example(&[(0, "ab", "C:"), (0, "cd", "C:")]);
        let first = 20 + 2 * 8 + 4;
        b[first..first + 2].copy_from_slice(&0xd800u16.to_le_bytes());
        assert_eq!(answer(&b, 32).unwrap().iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["cd"]);
        assert_eq!(answer(&example(&[(0, r"..\x", "C:"), (0, "", "C:"), (0, "x", "")]), 32), Some(vec![]));
    }
}
