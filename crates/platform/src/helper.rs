//! The copy of Smooth that runs as administrator for one change, and how it is started.
//!
//! It gets one word, which has to make sense to the last letter, and ends as soon as that is done. What it can change is decided in
//! `smooth_core::debloat` and `smooth_core::startup`.
use crate::{debloat, startup, util, wins};
use smooth_core::debloat::No;
use windows::core::{w, Error, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

/// The options for that copy.
pub(crate) const DEBLOAT: &str = "--allow";
pub(crate) const STARTUP: &str = "--allow-startup";
/// How it ends.
pub(crate) const DONE: i32 = 0;
pub(crate) const SENSELESS: i32 = 2;
pub(crate) const NO_ADMIN: i32 = 3;
pub(crate) const NOBODY: i32 = 4;
pub(crate) const REFUSED: i32 = 5;

/// If this program was started as that copy: does it, and says how to end.
pub fn serve(args: &[String]) -> Option<i32> {
    let first = args.first()?.as_str();
    let help = match first {
        DEBLOAT => debloat::help,
        STARTUP => startup::help,
        _ => return None,
    };
    Some(if let [_, order] = args { help(order) } else { SENSELESS })
}
pub(crate) fn elevated() -> bool {
    wins::elevated(std::process::id())
}

/// Windows asks the person, and a second copy of this program does what is in `order` and ends. Whether it was done has to be looked up.
pub(crate) fn ask(flag: &str, order: &str) -> Result<(), No> {
    let failed = |e: Error| if e.code() == ERROR_CANCELLED.to_hresult() { No::Declined } else { No::Failed(e.message()) };
    let exe = std::env::current_exe().map_err(|e| No::Failed(e.to_string()))?;
    let (exe, args) = (HSTRING::from(exe.as_os_str()), HSTRING::from(format!("{flag} {order}")));
    let folder = HSTRING::from(util::system("").as_os_str());
    unsafe {
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            lpDirectory: PCWSTR(folder.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        ShellExecuteExW(&mut i).map_err(failed)?;
        if i.hProcess.is_invalid() {
            return Ok(());
        }
        // It takes a moment. Whatever it says, only what is in the registry afterwards counts.
        let mut code = 0;
        let ended = WaitForSingleObject(i.hProcess, 30_000) == WAIT_OBJECT_0 && GetExitCodeProcess(i.hProcess, &mut code).is_ok();
        let _ = CloseHandle(i.hProcess);
        match code as i32 {
            _ if !ended => Err(No::Failed(Error::from(ERROR_TIMEOUT.to_hresult()).message())),
            NO_ADMIN => Err(No::Failed(Error::from(E_ACCESSDENIED).message())),
            // The rest shows in the values.
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_but_one_order() {
        let go = |a: &[&str]| serve(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        for none in [&[][..], &["--try"], &["--allowed"], &["edge-boost:none:0", DEBLOAT]] {
            assert_eq!(go(none), None);
        }
        for flag in [DEBLOAT, STARTUP] {
            for bad in [&[flag][..], &[flag, ""], &[flag, "x"], &[flag, "x", "y"], &[flag, "edge-boost:none:0", "--try"]] {
                assert_eq!(go(bad), Some(SENSELESS), "{bad:?}");
            }
        }
        // What one of them understands is nothing to the other.
        assert_eq!(go(&[STARTUP, "edge-boost:none:0"]), Some(SENSELESS));
    }
}
