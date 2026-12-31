//! Things the user keeps: to-dos, own events, screen time. Where they are kept is up to `platform::vault`.
use crate::date::Date;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

/// What is in a file, or `None` if there is no such file. One that is busy is tried again for a while; if it stays
/// busy that is an error, and never the same as no file: the next save would replace it.
pub fn bytes(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    let mut last = std::io::Error::other("busy");
    for wait in [0, 50, 150, 400, 900] {
        std::thread::sleep(std::time::Duration::from_millis(wait));
        match std::fs::read(path) {
            Ok(b) => return Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => last = e,
        }
    }
    Err(last)
}
/// What is written in a file, whatever editor it comes from.
pub fn text(b: &[u8]) -> String {
    if let Some(b) = b.strip_prefix(&[0xff, 0xfe]) {
        // What Notepad calls Unicode.
        return String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>());
    }
    String::from_utf8_lossy(b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(b)).into_owned()
}

/// For files that belong to other programs, which read them as they are.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    // Or a power cut could leave the new name with nothing behind it.
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

/// How a window of the program was left: the one to manage it from, or the small widget.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Left {
    pub at: Option<(i32, i32)>,
    /// In units of the interface.
    pub size: Option<(i32, i32)>,
    pub max: bool,
    pub no_picture: bool,
    /// The small widget is folded.
    pub folded: bool,
    /// It was pulled larger or smaller, 1 being the size it comes with, and how tall its list is since then.
    pub zoom: Option<f32>,
    pub list: Option<f32>,
    /// The same for the floating clipboard, which grows without what is in it growing.
    pub board: Option<(f32, f32)>,
    /// Where the small island is while it is unfolded, and where it was put unfolded, if that is elsewhere.
    pub small: Option<(i32, i32)>,
    pub wide: Option<(i32, i32)>,
}
impl Left {
    /// The small island stays where it is, whatever happens to what it unfolds into.
    pub fn fold(&mut self, on: bool) {
        if on == self.folded {
            return;
        }
        self.folded = on;
        if on {
            self.wide = self.at.filter(|_| self.small.is_some() && self.small != self.at);
            self.at = self.small.or(self.at);
        } else {
            self.small = self.at;
            self.at = self.wide.or(self.at);
        }
    }
    /// It was dragged to where it is now. The small island takes its place to unfold along.
    pub fn moved(&mut self) {
        if self.folded {
            self.wide = None;
        }
    }
}

/// A timer that outlives a restart of the program.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeptTimer {
    pub total: i64,
    /// Milliseconds that were left when it was written down.
    pub left: i64,
    /// That moment, in seconds since 1970.
    pub at: i64,
    pub paused: bool,
    pub focus: bool,
}
impl KeptTimer {
    /// It has ended while nobody was there to say so, not so long ago that nobody cares.
    pub fn missed(&self, utc: i64) -> bool {
        self.total > 0 && !self.paused && self.now(utc).is_none() && utc - self.at - self.left / 1000 < 12 * 3600
    }
    /// Milliseconds left now, if it still runs.
    pub fn now(&self, utc: i64) -> Option<i64> {
        let gone = if self.paused { 0 } else { (utc - self.at).max(0) * 1000 };
        Some(self.left - gone).filter(|l| self.total > 0 && *l > 0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Todo {
    pub text: String,
    pub done: bool,
    pub day: Date,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnEvent {
    pub title: String,
    pub start: i64,
    /// It begins at midnight. One without a time is kept there too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub midnight: bool,
}
impl OwnEvent {
    /// `minutes` after midnight, if somebody has said when.
    pub fn new(title: String, day: Date, minutes: Option<i64>) -> OwnEvent {
        OwnEvent { title, start: day.at(minutes.unwrap_or(0)), midnight: minutes == Some(0) }
    }
    pub fn timed(&self) -> bool {
        self.midnight || crate::date::minutes(self.start) != 0
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScreenTime {
    /// Day → app → seconds.
    pub days: BTreeMap<String, BTreeMap<String, i64>>,
}

impl ScreenTime {
    pub fn add(&mut self, day: Date, app: &str, secs: i64) {
        *self.days.entry(day.key()).or_default().entry(app.to_string()).or_default() += secs;
        let oldest = day.add(-60).key();
        self.days.retain(|k, _| *k >= oldest);
    }
    /// What was kept could only be read now, and comes on top of what was counted in the meantime.
    pub fn after(&mut self, old: ScreenTime) {
        for (day, apps) in std::mem::replace(self, old).days {
            let kept = self.days.entry(day).or_default();
            apps.into_iter().for_each(|(app, secs)| *kept.entry(app).or_default() += secs);
        }
    }
    pub fn total(&self, day: Date) -> i64 {
        self.days.get(&day.key()).map_or(0, |d| d.values().sum())
    }
    pub fn top(&self, day: Date, n: usize) -> Vec<(String, i64)> {
        let mut v: Vec<_> = self.days.get(&day.key()).into_iter().flatten().map(|(a, s)| (a.clone(), *s)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v.truncate(n);
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_folded_widget_goes_back_to_its_own_place() {
        let (icon, far, new) = (Some((1800, 40)), Some((900, 500)), Some((300, 700)));
        let mut l = Left { at: icon, folded: true, ..Default::default() };
        // It opens where the small island is, and goes back there wherever the open one was put.
        l.fold(false);
        assert_eq!((l.folded, l.at), (false, icon));
        l.at = far;
        l.fold(true);
        assert_eq!((l.folded, l.at), (true, icon));
        // The open one has a place of its own from then on, also after a restart.
        let mut l: Left = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        l.fold(false);
        assert_eq!(l.at, far);
        l.fold(false);
        assert_eq!(l.at, far);
        l.fold(true);
        l.fold(true);
        assert_eq!(l.at, icon);
        // Whoever takes the small one elsewhere wants it to open there.
        l.at = new;
        l.moved();
        l.fold(false);
        assert_eq!(l.at, new);
        // One that was never folded folds where it stands.
        let mut l = Left { at: far, ..Default::default() };
        l.moved();
        l.fold(true);
        assert_eq!(l.at, far);
        l.fold(false);
        assert_eq!(l.at, far);
    }
    #[test]
    fn midnight_is_a_time() {
        let d = Date::new(2026, 12, 31);
        let of = |m| OwnEvent::new("x".into(), d, m);
        assert_eq!([None, Some(0), Some(60)].map(|m| of(m).timed()), [false, true, true]);
        // One from before this was known.
        let old: OwnEvent = serde_json::from_str(r#"{"title":"x","start":86400}"#).unwrap();
        assert!(!old.timed());
        let kept: OwnEvent = serde_json::from_str(&serde_json::to_string(&of(Some(0))).unwrap()).unwrap();
        assert_eq!(kept, of(Some(0)));
    }
    #[test]
    fn a_timer_goes_on() {
        let t = KeptTimer { total: 600, left: 90_000, at: 1000, paused: false, focus: true };
        assert_eq!((t.now(1002), t.now(990), t.now(1090)), (Some(88_000), Some(90_000), None));
        assert_eq!(KeptTimer { paused: true, ..t }.now(5000), Some(90_000));
        assert_eq!(KeptTimer::default().now(0), None);
        let t = KeptTimer { total: 600, left: 90_000, at: 1000, paused: false, focus: false };
        assert_eq!([1050, 1090, 5000, 1090 + 12 * 3600].map(|n| t.missed(n)), [false, true, true, false]);
        assert!(!KeptTimer { paused: true, ..t }.missed(5000) && !KeptTimer::default().missed(50));
    }
    #[test]
    fn reads_what_editors_write() {
        for (bytes, t) in [(&b"\xef\xbb\xbf\xc5\xbb"[..], "Ż"), (b"\xff\xfe\x7b\x01a\0", "Ża"), (b"a = \xaf", "a = \u{fffd}"), (b"", "")] {
            assert_eq!(text(bytes), t);
        }
    }
    #[test]
    fn screen_time() {
        let mut s = ScreenTime::default();
        let d = Date::new(2026, 12, 24);
        s.add(d.add(-100), "Old", 5);
        s.add(d, "Edge", 60);
        s.add(d, "Notepad", 90);
        s.add(d, "Edge", 60);
        assert_eq!((s.total(d), s.top(d, 1)), (210, vec![("Edge".into(), 120)]));
        assert_eq!(s.days.len(), 1);
        let mut now = ScreenTime::default();
        now.add(d, "Edge", 1);
        now.after(s);
        assert_eq!(now.top(d, 2), vec![("Edge".into(), 121), ("Notepad".into(), 90)]);
    }
    #[test]
    fn what_cannot_be_read_is_not_taken_for_nothing() {
        use std::os::windows::fs::OpenOptionsExt;
        let p = std::env::temp_dir().join(format!("smooth-busy-{}.json", std::process::id()));
        std::fs::write(&p, "old").unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&p).unwrap();
        assert!(bytes(&p).is_err());
        drop(lock);
        assert_eq!(bytes(&p).unwrap().as_deref(), Some(&b"old"[..]));
        std::fs::remove_file(&p).unwrap();
        assert_eq!(bytes(&p).unwrap(), None);
    }
}
