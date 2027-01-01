//! What needs an administrator is done by programs of Windows, and Windows asks the person first.
//!
//! Smooth itself is never raised. Anybody who can write to its folder could replace it just before the question, and nobody would see that.
//! Which line is asked for is put together in `smooth_core::orders`.
use crate::util;
use smooth_core::debloat::No;
use smooth_core::orders::{self, Call, Job};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::Duration;
use windows::core::{w, Error, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

/// Have all of them changed, with as few questions as can be. What is said about each is only for the words: whether it was done has to be looked up.
/// `from`: what they were when this was planned, and `now`, what one of them is. Gives back too what others have made of them while a question was open.
pub(crate) fn ask<K: PartialEq>(jobs: &[Option<Job>], from: &[K], now: impl Fn(usize) -> Option<K>) -> (Vec<Said>, Vec<(usize, K)>) {
    let mut meanwhile = vec![];
    let said = orders::ask(
        jobs,
        &util::system("").to_string_lossy(),
        |i| now(i).as_ref() == Some(&from[i]),
        |c, of| {
            let (r, seen) = watched(|| open(c, w!("runas")), || of.iter().map(|i| now(*i)).collect::<Vec<_>>());
            let of_others = of.iter().zip(seen.into_iter().flatten()).filter_map(|(i, k)| Some((*i, k?)));
            meanwhile.extend(of_others.filter(|(i, k)| *k != from[*i]));
            r.and_then(|p| wait(p, c))
        },
    );
    (said, meanwhile)
}
/// Do `work` on a thread of its own, and look at something again and again until it is done. Gives back what was seen last before that.
fn watched<R: Send, S>(work: impl FnOnce() -> R + Send, look: impl Fn() -> S) -> (R, Option<S>) {
    std::thread::scope(|s| {
        let (tx, rx) = channel();
        s.spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let r = work();
            CoUninitialize();
            let _ = tx.send(r);
        });
        let mut last = None;
        loop {
            let seen = look();
            match rx.recv_timeout(Duration::from_millis(50)) {
                // What was seen a moment ago may be the change itself already, if the thread has only just told.
                Ok(r) => return (r, last),
                Err(RecvTimeoutError::Timeout) => last = Some(seen),
                Err(RecvTimeoutError::Disconnected) => panic!("the question ended badly"),
            }
        }
    })
}
/// A program that was started as administrator. `None`: there is no way to wait for it.
struct Started(Option<isize>);
type Said = Result<(), No>;
fn late() -> No {
    No::Late(Error::from(ERROR_TIMEOUT.to_hresult()).message())
}
/// Ask the person. This takes as long as they need.
fn open(c: &Call, how: PCWSTR) -> Result<Started, No> {
    let failed = |e: Error| if e.code() == ERROR_CANCELLED.to_hresult() { No::Declined } else { No::Failed(e.message()) };
    let (exe, args, folder) = (HSTRING::from(&c.exe), HSTRING::from(&c.args), HSTRING::from(util::system("").as_os_str()));
    unsafe {
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: how,
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            lpDirectory: PCWSTR(folder.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        ShellExecuteExW(&mut i).map_err(failed)?;
        Ok(Started((!i.hProcess.is_invalid()).then_some(i.hProcess.0 as isize)))
    }
}
fn wait(p: Started, c: &Call) -> Result<(), No> {
    let p = HANDLE(p.0.ok_or_else(late)? as _);
    unsafe {
        let mut code = 0;
        let ended = WaitForSingleObject(p, 30_000) == WAIT_OBJECT_0;
        let told = ended && GetExitCodeProcess(p, &mut code).is_ok();
        let _ = CloseHandle(p);
        match ended {
            false => Err(late()),
            // Of several, it is only the last one that is told.
            true if told && code == 0 && c.single => Ok(()),
            true => Err(No::Failed(String::new())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

    #[test]
    fn what_others_write_while_a_question_is_open_is_seen() {
        let value = AtomicU32::new(1);
        let sleep = |ms| std::thread::sleep(Duration::from_millis(ms));
        let (r, seen) = watched(|| (sleep(200), value.store(7, SeqCst), sleep(400)).1, || value.load(SeqCst));
        assert_eq!((r, seen), ((), Some(7)));
        // A program that asks nobody is waited for just the same.
        let of = |args: &str| Call { exe: util::system("cmd.exe").to_string_lossy().into(), args: args.into(), of: vec![0], single: true };
        for (args, done) in [("/d /c exit 0", Ok(())), ("/d /c exit 1", Err(No::Failed(String::new())))] {
            let (p, _) = watched(|| open(&of(args), w!("open")), || ());
            assert_eq!(wait(p.unwrap(), &of(args)), done);
        }
        // An answer at once leaves no time for anybody.
        assert_eq!(watched(|| 3, || 1).0, 3);
        // Nor is the change itself taken for that of somebody else.
        value.store(1, SeqCst);
        let (_, seen) = watched(|| (sleep(300), value.store(9, SeqCst)).1, || value.load(SeqCst));
        assert_eq!(seen, Some(1));
    }
}
