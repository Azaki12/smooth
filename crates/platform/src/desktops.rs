//! The virtual desktops. Windows has no official way to ask for them or to switch, so they are read where Explorer writes them down,
//! and switched with its own shortcuts, which stay the same from one version to the next.
use crate::util::{reg_bytes, reg_text};
use crate::Post;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";

#[derive(Clone, Debug, PartialEq)]
pub struct Desktops {
    /// What the user calls them. Most have no name.
    pub names: Vec<String>,
    pub now: usize,
}
impl Default for Desktops {
    fn default() -> Desktops {
        Desktops { names: vec![String::new()], now: 0 }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Go(usize),
    New,
    /// The one that is on show. Its windows go to the one before.
    Close,
    /// Show all of them.
    All,
}

/// Windows before 11 writes down which one is on show for each session.
fn session() -> String {
    let mut n = 0;
    unsafe {
        let _ = ProcessIdToSessionId(GetCurrentProcessId(), &mut n);
    }
    format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\SessionInfo\{n}\VirtualDesktops")
}
/// `{75B0DF4D-00CF-476F-89DA-F1B289A15F46}`, as it is written in names.
fn guid(b: &[u8]) -> String {
    let h = |r: std::ops::Range<usize>, turned: bool| {
        let d = b[r].iter().map(|b| format!("{b:02X}"));
        if turned {
            d.rev().collect::<String>()
        } else {
            d.collect()
        }
    };
    format!("{{{}-{}-{}-{}-{}}}", h(0..4, true), h(4..6, true), h(6..8, true), h(8..10, false), h(10..16, false))
}
fn made(all: Option<Vec<u8>>, now: Option<Vec<u8>>, name: impl Fn(&str) -> Option<String>) -> Desktops {
    let all = all.unwrap_or_default();
    let ids = all.as_chunks::<16>().0;
    if ids.is_empty() {
        return Desktops::default();
    }
    let at = now.and_then(|n| ids.iter().position(|i| i[..] == n[..])).unwrap_or(0);
    Desktops { names: ids.iter().map(|i| name(&guid(i)).unwrap_or_default()).collect(), now: at }
}
fn read() -> Desktops {
    let user = HKEY_CURRENT_USER;
    let now = reg_bytes(user, STORE, "CurrentVirtualDesktop").or_else(|| reg_bytes(user, &session(), "CurrentVirtualDesktop"));
    made(reg_bytes(user, STORE, "VirtualDesktopIDs"), now, |id| reg_text(user, &format!("{STORE}\\Desktops\\{id}"), "Name"))
}

/// Reports now and on every change, and sleeps in between.
pub fn watch(post: Post<Desktops>) {
    crate::util::thread("desktops", move || unsafe {
        let Ok(e) = CreateEventW(None, false, false, None) else { return };
        let keys: Vec<HKEY> = [STORE.to_string(), session()]
            .iter()
            .filter_map(|p| {
                let mut k = HKEY::default();
                RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(p), None, KEY_NOTIFY | KEY_READ, &mut k).is_ok().then_some(k)
            })
            .collect();
        let mut last = None;
        loop {
            // First the watch and then the look, or a change in between would be missed.
            let watched = keys.iter().filter(|k| RegNotifyChangeKeyValue(**k, true, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, Some(e), true).is_ok()).count();
            let now = read();
            if last.as_ref() != Some(&now) {
                last = Some(now.clone());
                post(now);
            }
            if watched == 0 || WaitForSingleObject(e, INFINITE) != WAIT_OBJECT_0 {
                return;
            }
        }
    });
}

/// The keys that go with Win for it, and how often.
fn keys(d: Do, now: &Desktops) -> Option<(&'static [VIRTUAL_KEY], usize)> {
    Some(match d {
        Do::Go(n) if n < now.names.len() && n > now.now => (&[VK_CONTROL, VK_RIGHT], n - now.now),
        Do::Go(n) if n < now.now => (&[VK_CONTROL, VK_LEFT], now.now - n),
        Do::Go(_) => return None,
        Do::New => (&[VK_CONTROL, VK_D], 1),
        Do::Close => (&[VK_CONTROL, VK_F4], 1),
        Do::All => (&[VK_TAB], 1),
    })
}
/// Only for a click of the user. `false`: a program with more rights is in front, and Windows does not take keys from us then.
pub fn ask(d: Do, now: &Desktops) -> bool {
    let Some((with, times)) = keys(d, now) else { return true };
    (0..times).all(|n| {
        if n > 0 {
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        crate::keys::with_win(with)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn they_are_read_as_explorer_writes_them() {
        let ids: Vec<u8> = (0..48).collect();
        let name = |id: &str| (id == "{13121110-1514-1716-1819-1A1B1C1D1E1F}").then(|| "Work".to_string());
        let d = made(Some(ids.clone()), Some(ids[32..].to_vec()), name);
        assert_eq!((d.names.join("|"), d.now), ("|Work|".into(), 2));
        assert_eq!(made(Some(ids.clone()), None, name).now, 0);
        assert_eq!(made(Some(ids), Some(vec![9; 16]), name).now, 0, "one that has just been closed");
        for nothing in [None, Some(vec![]), Some(vec![1, 2])] {
            assert_eq!(made(nothing, None, name), Desktops::default(), "somebody who never had more than one");
        }
        assert!(read().now < read().names.len());
    }
    #[test]
    fn it_takes_as_many_steps_as_there_are_in_between() {
        let d = Desktops { names: vec![String::new(); 4], now: 1 };
        assert_eq!(keys(Do::Go(3), &d), Some((&[VK_CONTROL, VK_RIGHT][..], 2)));
        assert_eq!(keys(Do::Go(0), &d), Some((&[VK_CONTROL, VK_LEFT][..], 1)));
        assert_eq!((keys(Do::Go(1), &d), keys(Do::Go(4), &d)), (None, None));
    }
}
