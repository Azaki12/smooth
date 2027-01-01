//! Asking Everything by voidtools for files. The bytes are made and read in `smooth_core::everything`; here they are sent, and waited for.
//! It is neither started nor installed, and looking for its window costs nothing.
use smooth_core::everything as core;
use smooth_core::files::{Hit, Why};
use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

pub use core::WINDOW;
/// It answers at once, or it is busy with something that takes longer than Windows does.
const PATIENCE: Duration = Duration::from_secs(1);

/// The first one that may be asked. Another program can have a window of that name in front of it.
fn there(class: &str) -> Option<HWND> {
    let (class, mut last) = (HSTRING::from(class), None);
    while let Ok(h) = unsafe { FindWindowExW(None, last, &class, None) } {
        if may_know(h) {
            return Some(h);
        }
        last = Some(h);
    }
    None
}
fn may_know(h: HWND) -> bool {
    match crate::util::standing(crate::wins::pid(h)) {
        Some((level, container)) => core::may_know(level, container),
        // Of one that runs as administrator Windows does not say it, and somebody with few rights can hide it. But only from a window of somebody
        // with more rights does Windows keep away a message nobody has ever heard of.
        None => unsafe { PostMessageW(Some(h), RegisterWindowMessageW(w!("SmoothNothing")), WPARAM(0), LPARAM(0)).is_err_and(|e| e.code() == ERROR_ACCESS_DENIED.to_hresult()) },
    }
}
/// What it finds, the newest first. `None` if it does not run. `current`: whether anybody still waits for it.
pub fn find(class: &str, text: &str, current: &dyn Fn() -> bool) -> Option<std::result::Result<Vec<Hit>, Why>> {
    there(class).map(|h| ask(h, text, core::MOST, current))
}
/// Its version if it can be asked. `None` if it does not run.
pub fn state(class: &str) -> Option<std::result::Result<String, Why>> {
    let h = there(class)?;
    // Not that it finds anything, only that it answers. An old one does not understand the question.
    Some(ask(h, "", 0, &|| true).map(|_| {
        let until = Instant::now() + PATIENCE;
        let v = core::VERSION.map(|n| number(h, n, until));
        v.iter().all(Option::is_some).then(|| v.map(|n| n.unwrap_or_default().to_string()).join(".")).filter(|v| v != "0.0.0").unwrap_or_default()
    }))
}

fn left(until: Instant) -> u32 {
    until.saturating_duration_since(Instant::now()).as_millis() as u32
}
fn send(h: HWND, m: u32, w: usize, l: isize, until: Instant) -> Option<usize> {
    let (ms, mut out) = (left(until), 0);
    if ms == 0 {
        return None;
    }
    let sent = unsafe { SendMessageTimeoutW(h, m, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, ms, Some(&mut out)) };
    (sent.0 != 0).then_some(out)
}
fn number(h: HWND, what: usize, until: Instant) -> Option<u32> {
    send(h, WM_USER, what, 0, until).map(|n| n as u32)
}

thread_local! {
    /// The mark of the answer this thread waits for, and the answer.
    static ANSWER: RefCell<(u32, Option<Vec<u8>>)> = const { RefCell::new((0, None)) };
}
/// So that an answer that comes too late is not taken for that to the next question.
static MARK: AtomicU32 = AtomicU32::new(0x536d);

fn ask(h: HWND, text: &str, max: u32, current: &dyn Fn() -> bool) -> std::result::Result<Vec<Hit>, Why> {
    let until = Instant::now() + PATIENCE;
    if number(h, core::LOADED, until).ok_or(Why::Silent)? == 0 {
        return Err(Why::Loading);
    }
    let me = Window::new().ok_or(Why::Silent)?;
    let mark = MARK.fetch_add(1, Relaxed);
    ANSWER.set((mark, None));
    let mut b = core::question(me.0 .0 as usize as u32, mark, max, text);
    let c = COPYDATASTRUCT { dwData: core::QUESTION, cbData: b.len() as u32, lpData: b.as_mut_ptr() as _ };
    let taken = send(h, WM_COPYDATA, me.0 .0 as usize, &c as *const _ as isize, until);
    let answer = if taken.is_some_and(|t| t != 0) { wait(until, current) } else { None };
    ANSWER.set((0, None));
    answer.and_then(|b| core::answer(&b, max)).ok_or(Why::Silent)
}
/// The answer is a message to the window of this thread.
fn wait(until: Instant, current: &dyn Fn() -> bool) -> Option<Vec<u8>> {
    loop {
        // It may have come while the question was still being sent.
        if let Some(b) = ANSWER.with_borrow_mut(|a| a.1.take()) {
            return Some(b);
        }
        let ms = left(until);
        if ms == 0 || !current() {
            return None;
        }
        unsafe {
            MsgWaitForMultipleObjectsEx(None, ms.min(30), QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
    }
}

/// Somewhere for the answer to go, for as long as one question takes.
struct Window(HWND);
impl Window {
    fn new() -> Option<Window> {
        unsafe {
            let hi = GetModuleHandleW(None).ok()?;
            // Only the first time does something.
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("SmoothAnswer"), ..Default::default() });
            CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("SmoothAnswer"), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None).ok().map(Window)
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
/// More than this no answer to one of our questions can have.
const HUGE: u32 = 64 << 20;
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m != WM_COPYDATA || l.0 == 0 {
            return DefWindowProcW(h, m, w, l);
        }
        let c = &*(l.0 as *const COPYDATASTRUCT);
        ANSWER.with_borrow_mut(|a| {
            let mine = a.0 != 0 && c.dwData == a.0 as usize && a.1.is_none() && !c.lpData.is_null() && c.cbData <= HUGE;
            if mine {
                // Windows has copied it into this program for as long as the message lasts.
                a.1 = Some(std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize).to_vec());
            }
            LRESULT(mine as isize)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// What a window that plays Everything does with a question.
    #[derive(Clone, Copy, PartialEq)]
    enum Plays {
        Well,
        /// It answers after it has said that it took the question.
        Later,
        Loading,
        Refuses,
        Never,
        /// It takes its time with every message.
        Hangs,
        Nonsense,
        WrongMark,
    }
    thread_local!(static PLAYS: std::cell::Cell<Plays> = const { std::cell::Cell::new(Plays::Well) });
    const LATER: usize = 1;

    unsafe fn reply(h: HWND, to: u32, mark: u32, b: &[u8]) {
        let c = COPYDATASTRUCT { dwData: mark as usize, cbData: b.len() as u32, lpData: b.as_ptr() as _ };
        unsafe { SendMessageW(HWND(to as usize as _), WM_COPYDATA, Some(WPARAM(h.0 as usize)), Some(LPARAM(&c as *const _ as isize))) };
    }
    unsafe extern "system" fn plays(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        let p = PLAYS.get();
        let good = || core::example(&[(0, "plan.txt", r"C:\Users\Ada")]);
        unsafe {
            match m {
                WM_USER if w.0 == core::LOADED => LRESULT((p != Plays::Loading) as isize),
                WM_USER if w.0 < 3 => LRESULT([1, 4, 1][w.0]),
                WM_COPYDATA => {
                    let c = &*(l.0 as *const COPYDATASTRUCT);
                    let b = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize);
                    let n = |i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
                    assert_eq!((c.dwData, n(0) as usize), (18, w.0), "who asks is who gets the answer");
                    match p {
                        // Nothing may be given when nothing was asked for.
                        _ if n(4) == 0 => reply(h, n(0), n(1), &core::example(&[])),
                        Plays::Well => reply(h, n(0), n(1), &good()),
                        Plays::Nonsense => reply(h, n(0), n(1), &good()[..30]),
                        Plays::WrongMark => reply(h, n(0), n(1) + 1, &good()),
                        Plays::Later => {
                            SetPropW(h, w!("to"), Some(HANDLE(n(0) as usize as _))).unwrap();
                            SetPropW(h, w!("mark"), Some(HANDLE(n(1) as usize as _))).unwrap();
                            SetTimer(Some(h), LATER, 120, None);
                        }
                        Plays::Hangs => std::thread::sleep(Duration::from_millis(1600)),
                        Plays::Refuses => return LRESULT(0),
                        Plays::Never | Plays::Loading => {}
                    }
                    LRESULT(1)
                }
                WM_TIMER => {
                    let _ = KillTimer(Some(h), LATER);
                    reply(h, GetPropW(h, w!("to")).0 as usize as u32, GetPropW(h, w!("mark")).0 as usize as u32, &good());
                    LRESULT(0)
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    LRESULT(0)
                }
                _ => DefWindowProcW(h, m, w, l),
            }
        }
    }
    /// One under a name of its own, so that a real one is never meant.
    fn with<R>(name: &str, p: Plays, f: impl FnOnce(&str) -> R) -> R {
        let class = format!("SmoothTestPlays{name}");
        let (tell, told) = mpsc::channel();
        let c = class.clone();
        let t = std::thread::spawn(move || unsafe {
            PLAYS.set(p);
            let c = HSTRING::from(c);
            let hi = GetModuleHandleW(None).unwrap();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plays), hInstance: hi.into(), lpszClassName: PCWSTR(c.as_ptr()), ..Default::default() });
            let h = CreateWindowExW(Default::default(), &c, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None).unwrap();
            tell.send(h.0 as isize).unwrap();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        });
        let h = told.recv().unwrap();
        let r = f(&class);
        unsafe { PostMessageW(Some(HWND(h as _)), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
        t.join().unwrap();
        r
    }

    #[test]
    fn where_it_does_not_run_there_is_nothing() {
        assert_eq!(find("SmoothTestNobody", "x", &|| true), None);
        assert_eq!(state("SmoothTestNobody"), None);
    }
    #[test]
    fn a_good_answer_arrives_at_once_or_later() {
        for (n, p) in [("Well", Plays::Well), ("Later", Plays::Later)] {
            with(n, p, |c| {
                for _ in 0..3 {
                    let v = find(c, "plan", &|| true).unwrap().unwrap();
                    assert_eq!(v, [Hit { name: "plan.txt".into(), path: r"C:\Users\Ada\plan.txt".into(), folder: false }]);
                }
                assert_eq!(state(c), Some(Ok("1.4.1".into())));
            });
        }
    }
    #[test]
    fn nobody_waits_for_an_answer_that_is_no_longer_wanted() {
        with("Gone", Plays::Never, |c| {
            let t = Instant::now();
            find(c, "plan", &|| t.elapsed() < Duration::from_millis(100));
            assert!(t.elapsed() < Duration::from_millis(600), "{:?}", t.elapsed());
        });
    }
    #[test]
    fn whatever_goes_wrong_is_over_soon() {
        for (n, p) in [("Loading", Plays::Loading), ("Refuses", Plays::Refuses), ("Never", Plays::Never), ("Hangs", Plays::Hangs), ("Nonsense", Plays::Nonsense), ("Mark", Plays::WrongMark)] {
            let t = Instant::now();
            let took = with(n, p, |c| {
                assert_eq!(find(c, "plan", &|| true), Some(Err(if p == Plays::Loading { Why::Loading } else { Why::Silent })), "{n}");
                t.elapsed()
            });
            assert!(took < PATIENCE + Duration::from_millis(600), "{n}: {took:?}");
        }
    }
}
