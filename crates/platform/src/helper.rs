//! What needs an administrator is done by programs of Windows, and Windows asks the person first.
//!
//! Smooth itself is never raised. Anybody who can write to its folder could replace it just before the question, and nobody would see that.
//! Which line is asked for is put together in `smooth_core::orders`.
use crate::util;
use smooth_core::debloat::No;
use smooth_core::orders::{self, Call, Job};
use windows::core::{w, Error, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

/// Have all of them changed, with as few questions as can be. What is said about each is only for the words: whether it was done has to be looked up.
/// `still`: whether a value is what it was when this was planned.
pub(crate) fn ask(jobs: &[Option<Job>], still: impl Fn(usize) -> bool) -> Vec<Result<(), No>> {
    orders::ask(jobs, &util::system("").to_string_lossy(), still, raise)
}
fn raise(c: &Call) -> Result<(), No> {
    let failed = |e: Error| if e.code() == ERROR_CANCELLED.to_hresult() { No::Declined } else { No::Failed(e.message()) };
    let late = || No::Late(Error::from(ERROR_TIMEOUT.to_hresult()).message());
    let (exe, args, folder) = (HSTRING::from(&c.exe), HSTRING::from(&c.args), HSTRING::from(util::system("").as_os_str()));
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
            // It runs, and there is no way to wait for it.
            return Err(late());
        }
        let mut code = 0;
        let ended = WaitForSingleObject(i.hProcess, 30_000) == WAIT_OBJECT_0;
        let told = ended && GetExitCodeProcess(i.hProcess, &mut code).is_ok();
        let _ = CloseHandle(i.hProcess);
        match ended {
            false => Err(late()),
            // Of several, it is only the last one that is told.
            true if told && code == 0 && c.single => Ok(()),
            true => Err(No::Failed(String::new())),
        }
    }
}
