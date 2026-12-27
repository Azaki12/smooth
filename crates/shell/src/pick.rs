//! Picking a file, and picking a colour from the screen.
use crate::jobs::{Link, Msg};
use smooth_core::color::Color;
use smooth_core::i18n::tr;
use std::sync::atomic::{AtomicI64, AtomicU8, Ordering::SeqCst};
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// What to choose from: what it is called, and how the names of such files end.
pub type Of<'a> = (&'a str, &'a str);

/// A picture. Blocks like the other two, so call it on its own thread.
pub fn file() -> Option<String> {
    open((tr("Picture"), "*.png;*.ico;*.jpg;*.jpeg;*.webp;*.bmp"))
}
pub fn open(of: Of) -> Option<String> {
    elsewhere(["open", of.0, of.1, ""])
}
/// Where to put something, starting with that name.
pub fn save(of: Of, name: &str) -> Option<String> {
    elsewhere(["save", of.0, of.1, name])
}

/// The option for `serve`.
pub const FLAG: &str = "--pick";
/// The window of Windows for files brings along whatever other programs have hung into it, and waits for slow drives. In a process of
/// its own it can take as long as it likes: the bar goes on, even if that one freezes or falls over.
fn elsewhere(how: [&str; 4]) -> Option<String> {
    use std::io::Read;
    use std::process::{Child, Command, Stdio};
    static OPEN: Mutex<Option<Child>> = Mutex::new(None);
    let mut p = Command::new(std::env::current_exe().ok()?).arg(FLAG).args(how).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    // The click was ours, so we may pass on the right to come to the front.
    let _ = unsafe { AllowSetForegroundWindow(p.id()) };
    let (mut told, me) = (p.stdout.take()?, p.id());
    let gone = |c: Option<Child>| {
        if let Some(mut c) = c {
            let _ = c.kill();
            let _ = c.wait();
        }
    };
    // Asking again closes the one that is still open, wherever it has got to.
    gone(OPEN.lock().unwrap().replace(p));
    let mut text = String::new();
    let read = told.read_to_string(&mut text);
    let mut last = OPEN.lock().unwrap();
    if last.as_ref().is_some_and(|c| c.id() == me) {
        gone(last.take());
    }
    read.ok().map(|_| text).filter(|t| !t.is_empty())
}
/// The other side of it: show the window and write down what was chosen.
pub fn serve(how: &[String]) {
    use std::io::Write;
    let [kind, label, ends, name] = how else { return };
    let chosen = match kind.as_str() {
        "save" => ask(&FileSaveDialog, (label, ends), Some(name)),
        _ => ask(&FileOpenDialog, (label, ends), None),
    };
    let _ = std::io::stdout().write_all(chosen.unwrap_or_default().as_bytes());
}
fn ask(kind: &GUID, of: Of, name: Option<&str>) -> Option<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileDialog = CoCreateInstance(kind, None, CLSCTX_ALL).ok()?;
        let (label, ends) = (HSTRING::from(of.0), HSTRING::from(of.1));
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(label.as_ptr()), pszSpec: PCWSTR(ends.as_ptr()) }]).ok()?;
        if let Some(n) = name {
            d.SetFileName(&HSTRING::from(n)).ok()?;
            // `*.toml`: whoever types a name without an ending gets it.
            d.SetDefaultExtension(&HSTRING::from(of.1.trim_start_matches("*."))).ok()?;
        }
        d.Show(None).ok()?;
        d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok().map(smooth_platform::util::take)
    }
}

/// Where the pointer is while a colour is being picked: x above, y below.
static AT: AtomicI64 = AtomicI64::new(0);
static STATE: AtomicU8 = AtomicU8::new(IDLE);
const IDLE: u8 = 0;
const LOOKING: u8 = 1;
const TAKEN: u8 = 2;
const DROPPED: u8 = 3;

fn under(x: i32, y: i32) -> Color {
    unsafe {
        let dc = GetDC(None);
        let c = GetPixel(dc, x, y).0;
        ReleaseDC(None, dc);
        smooth_core::color::rgb((c & 0xff) << 16 | (c & 0xff00) | (c >> 16 & 0xff))
    }
}
fn finish(state: u8) -> LRESULT {
    STATE.store(state, SeqCst);
    unsafe { PostQuitMessage(0) };
    LRESULT(1)
}
// Reading a pixel can take a whole frame, and every movement of the mouse waits for this
// function. So it only writes down where the pointer is.
unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 && STATE.load(SeqCst) == LOOKING {
            let p = (*(l.0 as *const MSLLHOOKSTRUCT)).pt;
            AT.store((p.x as i64) << 32 | p.y as u32 as i64, SeqCst);
            match w.0 as u32 {
                // Both the press and the release are ours, so nothing under the pointer is clicked.
                WM_LBUTTONDOWN | WM_RBUTTONDOWN => return LRESULT(1),
                WM_LBUTTONUP => return finish(TAKEN),
                WM_RBUTTONUP => return finish(DROPPED),
                _ => {}
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}
unsafe extern "system" fn keys(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 && (*(l.0 as *const KBDLLHOOKSTRUCT)).vkCode == VK_ESCAPE.0 as u32 {
            return finish(DROPPED);
        }
        CallNextHookEx(None, code, w, l)
    }
}

/// Follow the pointer until a click, Esc or the right button.
pub fn colour(link: &Link) {
    if STATE.compare_exchange(IDLE, LOOKING, SeqCst, SeqCst).is_err() {
        return;
    }
    let (x, y) = smooth_platform::util::cursor();
    AT.store((x as i64) << 32 | y as u32 as i64, SeqCst);
    smooth_platform::util::thread("colour hook", || unsafe {
        let hooks = [SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0), SetWindowsHookExW(WH_KEYBOARD_LL, Some(keys), None, 0)];
        if hooks.iter().all(|h| h.is_ok()) {
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {}
        } else {
            STATE.store(DROPPED, SeqCst);
        }
        for h in hooks.into_iter().flatten() {
            let _ = UnhookWindowsHookEx(h);
        }
    });
    let link = link.clone();
    smooth_platform::util::thread("colour", move || {
        let mut last = None;
        loop {
            let state = STATE.load(SeqCst);
            let at = AT.load(SeqCst);
            let (x, y) = ((at >> 32) as i32, at as i32);
            if state == DROPPED {
                link.send(Msg::Picked(None));
                break;
            }
            // What is under a resting pointer may change as well.
            let now = (under(x, y), x, y, state == TAKEN);
            if last != Some(now) {
                last = Some(now);
                link.send(Msg::Picked(last));
            }
            if state == TAKEN {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        STATE.store(IDLE, SeqCst);
    });
}
