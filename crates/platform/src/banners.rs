//! The banner Windows shows a notification in. It is one window that is always there and only comes up when it is needed. While Smooth tells the
//! same it is made transparent, and clicks go through it: nothing is changed in the settings of Windows, notifications still make their sound and
//! are listed, and when Smooth is gone it is as before.
use crate::taskbar::ask;
use crate::util::process_path;
use crate::wins::{class, cloaked, pid, title};
use std::sync::OnceLock;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("Windows.UI.Core.CoreWindow");
/// What makes a window transparent, and lets clicks through.
const VEIL: i32 = (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as i32;

/// The window is known only by its title, which is in the language of Windows. The words are the first ones in this file.
fn names() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut all = vec!["New notification".to_string()];
        unsafe {
            let how = LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE | LOAD_LIBRARY_SEARCH_SYSTEM32;
            if let Ok(dll) = LoadLibraryExW(w!("NotificationController.dll"), None, how) {
                let mut b = [0u16; 200];
                let n = LoadStringW(Some(dll.into()), 100, PWSTR(b.as_mut_ptr()), b.len() as i32);
                if n > 0 {
                    all.push(String::from_utf16_lossy(&b[..n as usize]));
                }
                let _ = FreeLibrary(dll);
            }
        }
        all
    })
}
/// Whether that window is the one.
pub(crate) fn is_one(h: HWND) -> bool {
    class(h) == "Windows.UI.Core.CoreWindow" && names().contains(&title(crate::util::id(h))) && process_path(pid(h)).is_some_and(|p| p.to_lowercase().ends_with("\\shellexperiencehost.exe"))
}
fn all() -> Vec<HWND> {
    let (mut out, mut after) = (vec![], None);
    while let Ok(h) = unsafe { FindWindowExW(None, after, CLASS, None) } {
        if is_one(h) {
            out.push(h);
        }
        after = Some(h);
    }
    out
}
/// Those that show something now, or would if they could be seen.
pub(crate) fn up() -> Vec<HWND> {
    all().into_iter().filter(|h| !cloaked(*h)).collect()
}

fn veiled(h: HWND) -> bool {
    let (mut alpha, mut how) = (255, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
    unsafe { GetLayeredWindowAttributes(h, None, Some(&mut alpha), Some(&mut how)).is_ok() && how.contains(LWA_ALPHA) && alpha == 0 }
}
fn veil(h: HWND) {
    unsafe {
        if !veiled(h) {
            SetWindowLongW(h, GWL_EXSTYLE, GetWindowLongW(h, GWL_EXSTYLE) | VEIL);
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
        }
    }
}
fn unveil(h: HWND) {
    unsafe {
        if veiled(h) {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongW(h, GWL_EXSTYLE, GetWindowLongW(h, GWL_EXSTYLE) & !VEIL);
        }
    }
}

/// Keep it out of sight. After the program that owns it has started again there is a new one, which knows nothing of that.
pub fn hide() {
    ask(|| all().into_iter().for_each(veil));
}
/// Let it be seen.
pub fn show() {
    ask(reveal);
}
/// The same, from any process, and done when it returns.
pub fn reveal() {
    all().into_iter().for_each(unveil);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_window_is_as_before_afterwards() {
        unsafe {
            let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
            let h = CreateWindowExW(ex, w!("STATIC"), None, WS_POPUP, 0, 0, 9, 9, None, None, None, None).unwrap();
            let before = GetWindowLongW(h, GWL_EXSTYLE);
            unveil(h);
            assert_eq!(GetWindowLongW(h, GWL_EXSTYLE), before, "nothing was done to it");
            veil(h);
            veil(h);
            assert!(veiled(h));
            assert_eq!(GetWindowLongW(h, GWL_EXSTYLE), before | VEIL);
            unveil(h);
            assert!(!veiled(h));
            assert_eq!(GetWindowLongW(h, GWL_EXSTYLE), before);
            assert!(!is_one(h));
            let _ = DestroyWindow(h);
        }
    }
    #[test]
    #[ignore = "hides the real banner of Windows for ten seconds, in which somebody has to send a notification"]
    fn on_the_real_desktop() {
        let one = all();
        assert_eq!(one.len(), 1, "{:?}", names());
        let style = || unsafe { GetWindowLongW(one[0], GWL_EXSTYLE) };
        let before = style();
        assert!(!veiled(one[0]), "somebody hides it already");
        let (tx, seen) = std::sync::mpsc::channel();
        crate::wins::watch(std::sync::Arc::new(move |c| {
            if let crate::wins::Change::Banner(up) = c {
                let _ = tx.send(up);
            }
        }));
        hide();
        std::thread::sleep(Duration::from_secs(10));
        let hidden = veiled(one[0]);
        show();
        assert!(crate::taskbar::finish(Duration::from_secs(5)));
        assert!(hidden && !veiled(one[0]));
        assert_eq!(style(), before);
        assert_eq!(seen.try_iter().collect::<Vec<_>>(), [true, false]);
    }
}
