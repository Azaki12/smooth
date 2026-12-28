//! Notifications that other apps show.
use crate::sqlite::Db;
use crate::Post;
use smooth_core::looks::Looks;
use smooth_core::toast::{face, lines, link, rings, Face};
use std::collections::HashSet;
use std::ffi::CStr;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime};
use windows::core::*;
use windows::UI::Notifications::Management::*;
use windows::UI::Notifications::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    /// Seconds since 1970, UTC.
    pub at: i64,
    pub face: Option<Face>,
    /// Where a click leads, when the notification says so itself.
    pub link: Option<String>,
    /// It waits for an answer, which only the banner of Windows can take.
    pub rings: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Windows does not let us read them.
    Denied,
    /// Everything there is, and which of it is new.
    All(Vec<Note>, Vec<u32>),
}
#[derive(Clone, Copy, Debug)]
pub enum Cmd {
    Look,
    Remove(u32),
    Clear,
}

/// The list that Windows itself keeps.
fn database() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows\Notifications\wpndatabase.db"))
}
type Stamp = (u64, SystemTime);
/// Changes whenever a notification comes or goes, and costs next to nothing to ask for. The time in the
/// folder lags behind, only an open file tells the real one.
fn stamp(db: &Path) -> Option<(Stamp, Option<Stamp>)> {
    let of = |p: PathBuf| {
        let m = File::open(p).ok()?.metadata().ok()?;
        Some((m.len(), m.modified().ok()?))
    };
    // New entries go to a second file first, which is not always there.
    Some((of(db.into())?, of(db.with_extension("db-wal"))))
}

/// How often to see whether anything was written. That is only a look at two files.
const TURN: Duration = Duration::from_millis(200);
/// Asking Windows is another matter: it can keep it busy for seconds, and writes to the same files.
const ASK: Duration = Duration::from_millis(1500);
/// Whether it still lets us read them.
const CHECK: Duration = Duration::from_secs(60);

fn filetime() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| (d.as_nanos() / 100) as i64 + 11_644_473_600 * 10_000_000)
}
/// The numbers of all there are, and nothing else.
fn numbers(db: &Db) -> Option<Vec<u32>> {
    const ALL: &CStr = c"SELECT DISTINCT Id FROM Notification WHERE Type = 'toast' AND (ExpiryTime = 0 OR ExpiryTime > ?1) ORDER BY Id";
    db.rows(ALL, filetime())?.iter().map(|r| r[0].parse().ok()).collect()
}
/// Read them from the list that Windows itself keeps. The official way to the words of a notification brings
/// some builds of Windows 11 down, along with whoever asked, as soon as there are three of them. It also leaves
/// out the pictures. `None` when the list cannot be read or looks different than expected. `known` are those
/// from the last time.
fn read(db: &Db, ids: &[u32], known: &[Note]) -> Option<Vec<Note>> {
    const ONE: &CStr = c"SELECT n.Payload, h.PrimaryId, n.ArrivalTime FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE n.Type = 'toast' AND n.Id = ?1 ORDER BY n.ArrivalTime DESC LIMIT 1";
    let mut out = vec![];
    for id in ids {
        let Some([xml, sender, at]) = db.rows(ONE, *id as i64)?.pop().and_then(|r| <[String; 3]>::try_from(r).ok()) else { continue };
        let mut lines = lines(&xml);
        let title = if lines.is_empty() { String::new() } else { lines.remove(0) };
        out.push(Note {
            id: *id,
            app: known.iter().find(|n| n.aumid == sender).map_or_else(|| crate::apps::sender_name(&sender), |n| n.app.clone()),
            aumid: sender,
            title,
            body: lines.join("\n"),
            at: at.parse::<i64>().unwrap_or(0) / 10_000_000 - 11_644_473_600,
            face: face(&xml),
            link: link(&xml),
            rings: rings(&xml),
        });
    }
    Some(out)
}
/// The official way, in case the other one stops working.
fn ask(n: &UserNotification) -> Result<Note> {
    // Windows does not say who sent it when the program was not installed as a package.
    let info = n.AppInfo().ok();
    let mut lines = vec![];
    for b in n.Notification()?.Visual()?.Bindings()? {
        for t in b.GetTextElements()? {
            let t = t.Text()?.to_string();
            if !t.trim().is_empty() {
                lines.push(t.trim().to_string());
            }
        }
    }
    let title = if lines.is_empty() { String::new() } else { lines.remove(0) };
    Ok(Note {
        id: n.Id()?,
        app: info.as_ref().and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok()).map(|s| s.to_string()).unwrap_or_default(),
        aumid: info.and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string()).unwrap_or_default(),
        title,
        body: lines.join("\n"),
        at: n.CreationTime()?.UniversalTime / 10_000_000 - 11_644_473_600,
        face: None,
        link: None,
        rings: false,
    })
}

/// Removing or clearing a notification through the listener does not always take: Windows keeps handing
/// the same ones back, so they would reappear. We remember the ids the user got rid of and leave them out
/// until Windows drops them for good. `present` are the ids it lists now; `cleared` means the user just
/// cleared everything.
fn still_gone(gone: &mut HashSet<u32>, present: &[u32], cleared: bool) {
    if cleared {
        gone.extend(present.iter().copied());
    }
    // Once Windows forgets one, so do we, so a later notification may reuse its id.
    gone.retain(|id| present.contains(id));
}

/// What only Windows can say or do.
trait Official {
    fn allowed(&self) -> bool;
    /// All there are, in case the list cannot be read.
    fn all(&self) -> Option<Vec<Note>>;
    fn remove(&self, id: u32);
    fn clear(&self);
}
fn yes(s: Result<UserNotificationListenerAccessStatus>) -> bool {
    s.is_ok_and(|s| s == UserNotificationListenerAccessStatus::Allowed)
}
impl Official for UserNotificationListener {
    fn allowed(&self) -> bool {
        yes(self.GetAccessStatus())
    }
    fn all(&self) -> Option<Vec<Note>> {
        let list = self.GetNotificationsAsync(NotificationKinds::Toast).and_then(|a| a.join()).ok()?;
        Some(list.into_iter().filter_map(|n| ask(&n).ok()).collect())
    }
    fn remove(&self, id: u32) {
        let _ = self.RemoveNotification(id);
    }
    fn clear(&self) {
        let _ = self.ClearNotifications();
    }
}

pub fn start(post: Post<Event>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    crate::util::thread("notifications", move || {
        let (Ok(l), Some(db)) = (UserNotificationListener::Current(), database()) else { return post(Event::Denied) };
        let denied = !l.allowed() && !yes(l.RequestAccessAsync().and_then(|a| a.join()));
        if denied {
            post(Event::Denied);
        }
        run(&l, &db, denied, rx, post);
    });
    tx
}
fn run(l: &impl Official, path: &Path, mut denied: bool, rx: Receiver<Cmd>, post: Post<Event>) {
    let mut last: Vec<Note> = vec![];
    // What there was at the last look, words or not.
    let mut looked: Vec<u32> = vec![];
    let mut seen: Option<HashSet<u32>> = None;
    // The ones the user removed or cleared, kept out until Windows stops listing them.
    let mut gone: HashSet<u32> = HashSet::new();
    // Still to be done, if the look right after it fails.
    let (mut cleared, mut forced) = (false, false);
    let mut looks = Looks::default();
    let (mut checked, mut asked): (Option<Instant>, Option<Instant>) = (None, None);
    // How often in a row the list could not be read, or had something missing.
    let (mut unread, mut late) = (0, 0);
    let lately = |t: Option<Instant>, d| t.is_some_and(|t| t.elapsed() < d);
    loop {
        // The change event only works for packaged apps, so look every now and then. Asking Windows for the list makes it
        // write to its files, so whoever does that whenever something was written never stops.
        match rx.recv_timeout(TURN) {
            Ok(Cmd::Remove(id)) => {
                l.remove(id);
                gone.insert(id);
                forced = true;
                looks.again();
            }
            Ok(Cmd::Clear) => {
                l.clear();
                (cleared, forced) = (true, true);
                looks.again();
            }
            Ok(Cmd::Look) => looks.again(),
            Err(RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
        // Before the look: what is written during it counts for the next one.
        if !looks.due(stamp(path)) {
            continue;
        }
        let list = Db::open(path).and_then(|db| Some((numbers(&db)?, db)));
        let same = !forced && !denied && seen.is_some() && list.as_ref().is_some_and(|(ids, _)| *ids == looked);
        if same && lately(checked, CHECK) {
            unread = 0;
            continue;
        }
        if denied && lately(checked, ASK) {
            looks.again();
            continue;
        }
        checked = Some(Instant::now());
        if !l.allowed() {
            if !denied {
                // It was taken back while we are running.
                (denied, forced) = (true, true);
                post(Event::Denied);
            }
            looks.again();
            continue;
        }
        let (ids, mut now) = match list.and_then(|(ids, db)| Some((read(&db, &ids, &last)?, ids))) {
            Some((now, ids)) => {
                unread = 0;
                (ids, now)
            }
            // Windows may be writing.
            None if unread < 5 => {
                unread += 1;
                looks.again();
                continue;
            }
            None if lately(asked, ASK) => {
                looks.again();
                continue;
            }
            None => {
                let all = l.all();
                asked = Some(Instant::now());
                let Some(all) = all else {
                    looks.again();
                    continue;
                };
                (all.iter().map(|n| n.id).collect(), all)
            }
        };
        still_gone(&mut gone, &ids, cleared);
        (cleared, forced) = (false, false);
        // One that is not whole yet is the next time. If it never is, that is that.
        late = if now.len() < ids.len() && late < 5 { late + 1 } else { 0 };
        looked = if late == 0 {
            ids
        } else {
            looks.again();
            vec![]
        };
        now.retain(|n| !n.title.is_empty() || !n.body.is_empty());
        // Leave out the ones the user got rid of, so a closed panel stays cleared.
        now.retain(|n| !gone.contains(&n.id));
        now.sort_by_key(|n| std::cmp::Reverse(n.at));
        let ids: HashSet<u32> = now.iter().map(|n| n.id).collect();
        // What was there before we started is not news.
        let new = seen.as_ref().map_or(vec![], |s| ids.difference(s).copied().collect());
        seen = Some(ids);
        if now != last || denied {
            denied = false;
            last = now.clone();
            post(Event::All(now, new));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
    use std::sync::Arc;

    #[derive(Default)]
    struct Fake {
        denies: AtomicBool,
        lists: AtomicUsize,
        checks: AtomicUsize,
    }
    impl Official for Arc<Fake> {
        fn allowed(&self) -> bool {
            self.checks.fetch_add(1, SeqCst);
            !self.denies.load(SeqCst)
        }
        fn all(&self) -> Option<Vec<Note>> {
            self.lists.fetch_add(1, SeqCst);
            Some(vec![])
        }
        fn remove(&self, _: u32) {}
        fn clear(&self) {}
    }
    /// A list like that of Windows, in a folder of its own.
    struct List(PathBuf, crate::sqlite::tests::Made);
    impl List {
        fn new(name: &str) -> List {
            let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let db = crate::sqlite::tests::Made::new(&dir.join("a.db"));
            db.run("PRAGMA journal_mode=WAL; CREATE TABLE Notification(Id, HandlerId, Type, Payload, ExpiryTime, ArrivalTime); CREATE TABLE NotificationHandler(RecordId, PrimaryId, ModifiedTime); INSERT INTO NotificationHandler VALUES(7, 'Some.App', 0)");
            List(dir, db)
        }
        fn path(&self) -> PathBuf {
            self.0.join("a.db")
        }
        fn add(&self, id: u32, kind: &str, ends: i64) {
            self.1.run(&format!("INSERT INTO Notification VALUES({id}, 7, '{kind}', '<toast><visual><binding template=\"ToastGeneric\"><text>Title {id}</text><text>Words</text></binding></visual></toast>', {ends}, {})", filetime()));
        }
    }
    impl Drop for List {
        fn drop(&mut self) {
            self.1.close();
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn running(l: &List, fake: &Arc<Fake>) -> (Sender<Cmd>, Receiver<Event>) {
        let ((tx, rx), (to, out)) = (channel(), channel());
        let (path, fake) = (l.path(), fake.clone());
        std::thread::spawn(move || run(&fake, &path, false, rx, Arc::new(move |e| drop(to.send(e)))));
        (tx, out)
    }
    fn news(e: Event) -> Vec<u32> {
        let Event::All(_, new) = e else { panic!("{e:?}") };
        new
    }
    const SOON: Duration = Duration::from_millis(1000);

    #[test]
    fn a_new_one_is_told_at_once_and_windows_is_not_asked() {
        let (l, fake) = (List::new("quick"), Arc::new(Fake::default()));
        l.add(1, "toast", 0);
        let (_tx, out) = running(&l, &fake);
        assert_eq!(news(out.recv_timeout(SOON).unwrap()), [0u32; 0], "it was there before");
        for id in 2..5 {
            l.add(id, "toast", filetime() + 600_000_000);
            assert_eq!(news(out.recv_timeout(SOON).unwrap()), [id]);
        }
        assert_eq!(fake.lists.load(SeqCst), 0);
    }
    /// Asking Windows made it write, and what it wrote was a reason to ask again.
    #[test]
    fn writing_without_news_is_no_reason_to_ask_windows() {
        let (l, fake) = (List::new("noise"), Arc::new(Fake::default()));
        l.add(1, "toast", 0);
        let (_tx, out) = running(&l, &fake);
        out.recv_timeout(SOON).unwrap();
        for i in 0..40 {
            l.1.run(&format!("UPDATE NotificationHandler SET ModifiedTime = {i}"));
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(out.try_recv().is_err());
        assert_eq!((fake.lists.load(SeqCst), fake.checks.load(SeqCst)), (0, 1));
    }
    #[test]
    fn only_messages_that_still_count_are_listed() {
        let l = List::new("sorts");
        l.add(1, "toast", 0);
        l.add(2, "tile", 0);
        l.add(3, "toast", filetime() - 10_000_000);
        l.add(4, "toast", filetime() + 600_000_000);
        // Another kind may have the same number.
        l.add(4, "badge", 0);
        let db = Db::open(&l.path()).unwrap();
        let ids = numbers(&db).unwrap();
        assert_eq!(ids, [1, 4]);
        let notes = read(&db, &ids, &[]).unwrap();
        assert_eq!(notes.iter().map(|n| (n.id, n.title.as_str(), n.body.as_str(), n.aumid.as_str())).collect::<Vec<_>>(), [(1, "Title 1", "Words", "Some.App"), (4, "Title 4", "Words", "Some.App")]);
    }
    #[test]
    fn a_list_that_cannot_be_read_is_asked_for() {
        let (l, fake) = (List::new("other"), Arc::new(Fake::default()));
        l.1.run("DROP TABLE Notification");
        let (_tx, _out) = running(&l, &fake);
        std::thread::sleep(Duration::from_millis(2300));
        assert_eq!(fake.lists.load(SeqCst), 1, "but not all the time");
    }
    #[test]
    fn nothing_is_read_without_leave() {
        let (l, fake) = (List::new("leave"), Arc::new(Fake::default()));
        l.add(1, "toast", 0);
        let (_tx, out) = running(&l, &fake);
        out.recv_timeout(SOON).unwrap();
        fake.denies.store(true, SeqCst);
        l.add(2, "toast", 0);
        assert_eq!(out.recv_timeout(SOON).unwrap(), Event::Denied);
        fake.denies.store(false, SeqCst);
        assert_eq!(news(out.recv_timeout(ASK + SOON).unwrap()), [2]);
    }

    #[test]
    fn cleared_notifications_stay_gone_until_windows_drops_them() {
        let mut gone = HashSet::new();
        // The user clears while 1, 2 and 3 are listed: all are remembered.
        still_gone(&mut gone, &[1, 2, 3], true);
        assert_eq!(gone, HashSet::from([1, 2, 3]));
        // Windows keeps handing the same ones back: still left out, so the reopened panel is empty.
        still_gone(&mut gone, &[3, 2, 1], false);
        assert_eq!(gone, HashSet::from([1, 2, 3]));
        // Windows finally drops 2: forgotten, the other two stay out.
        still_gone(&mut gone, &[1, 3], false);
        assert_eq!(gone, HashSet::from([1, 3]));
        // A genuinely new notification is not held back.
        still_gone(&mut gone, &[1, 3, 4], false);
        assert!(!gone.contains(&4));
        // Once they all leave, nothing is remembered and an id may be reused.
        still_gone(&mut gone, &[], false);
        assert!(gone.is_empty());
    }

    #[test]
    fn one_removed_notification_does_not_come_back() {
        // The user dismissed 7 while 7 and 8 were listed.
        let mut gone = HashSet::from([7]);
        still_gone(&mut gone, &[7, 8], false);
        assert!(gone.contains(&7), "held back while Windows still lists it");
        still_gone(&mut gone, &[8], false);
        assert!(gone.is_empty(), "forgotten once Windows drops it");
    }
}
