//! Asking Windows who is there: a face, a finger or the PIN.
use crate::util::hwnd;
use windows::core::*;
use windows::Security::Credentials::UI::*;
use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
use windows_future::IAsyncOperation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// It is the one who is signed in.
    Yes,
    /// Somebody else, or nobody who wants to say.
    No,
    /// Windows Hello is not set up here, so nobody can be asked.
    Nobody,
}

/// Whether there is somebody to ask. Blocks for a moment.
pub fn ready() -> bool {
    UserConsentVerifier::CheckAvailabilityAsync().and_then(|a| a.join()).is_ok_and(there)
}
fn there(a: UserConsentVerifierAvailability) -> bool {
    // One that is busy is there, and says no for now.
    matches!(a, UserConsentVerifierAvailability::Available | UserConsentVerifierAvailability::DeviceBusy)
}
/// Ask. Windows shows its own window over that one and says why. Blocks until there is an answer, so on a thread of its own.
pub fn ask(over: isize, why: &str) -> Answer {
    let ask = || -> Result<Answer> {
        if !there(UserConsentVerifier::CheckAvailabilityAsync()?.join()?) {
            return Ok(Answer::Nobody);
        }
        let f = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        let a: IAsyncOperation<UserConsentVerificationResult> = unsafe { f.RequestVerificationForWindowAsync(hwnd(over), &HSTRING::from(why))? };
        Ok(if a.join()? == UserConsentVerificationResult::Verified { Answer::Yes } else { Answer::No })
    };
    // Whatever goes wrong is no yes.
    ask().unwrap_or(Answer::No)
}
