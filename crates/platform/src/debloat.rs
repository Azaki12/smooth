//! The values behind the switches against what Windows does for its maker, the copy of Smooth that writes those for an administrator, and the
//! apps of Windows that can be removed.
//!
//! What can be written is the list in `smooth_core::debloat`. Nothing here takes a path or the name of a value from anybody.
use crate::util::{reg_drop, reg_set_u32, reg_text, reg_typed, reg_u32};
use crate::{apps, stats, util, wins};
use smooth_core::debloat::{self as core, Change, Edition, Extra, Hive, Id, Kept, No, Places, Store, Value, Windows};
use smooth_core::removal::Remove;
use std::result::Result;
use windows::core::{Error, HSTRING, PCWSTR, PWSTR};
use windows::Management::Deployment::PackageManager;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

/// The option for that copy. It ends as soon as the values are written.
pub const FLAG: &str = "--allow";
/// How it ends.
const DONE: i32 = 0;
const SENSELESS: i32 = 2;
const NO_ADMIN: i32 = 3;
const NOBODY: i32 = 4;
const REFUSED: i32 = 5;

/// What the Windows here is.
pub fn windows() -> Windows {
    const AT: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let text = |name| reg_text(HKEY_LOCAL_MACHINE, AT, name).unwrap_or_default();
    Windows { build: text("CurrentBuildNumber").parse().unwrap_or(0), rev: reg_u32(HKEY_LOCAL_MACHINE, AT, "UBR").unwrap_or(0), edition: Edition::of(&text("EditionID")) }
}

/// The values in the registry.
pub struct Registry {
    user: (HKEY, String),
    machine: (HKEY, String),
}
impl Default for Registry {
    fn default() -> Registry {
        Registry { user: (HKEY_CURRENT_USER, String::new()), machine: (HKEY_LOCAL_MACHINE, String::new()) }
    }
}
impl Registry {
    fn at(&self, id: Id) -> (HKEY, String, &'static str) {
        let (hive, key, name) = id.place();
        let (root, before) = if hive == Hive::User { &self.user } else { &self.machine };
        (*root, format!("{before}{key}"), name)
    }
}
impl Places for Registry {
    fn get(&self, id: Id) -> Result<Kept, String> {
        let (root, key, name) = self.at(id);
        match reg_typed(root, &key, name) {
            Ok(Some((kind, b))) => Ok(Kept::read(id, kind == REG_DWORD, &b)),
            Ok(None) => Ok(Kept::Is(None)),
            Err(e) => Err(e.message()),
        }
    }
    fn write(&mut self, id: Id, v: Value) -> Result<(), String> {
        let (root, key, name) = self.at(id);
        match v {
            Some(n) => reg_set_u32(root, &key, name, n),
            None => reg_drop(root, &key, name),
        }
        .map_err(|e| e.message())
    }
}
impl Store for Registry {
    /// Windows asks the person, and a second copy of this program does these changes and ends.
    fn ask(&mut self, all: &[Change]) -> Result<(), No> {
        let failed = |e: Error| if e.code() == ERROR_CANCELLED.to_hresult() { No::Declined } else { No::Failed(e.message()) };
        let exe = std::env::current_exe().map_err(|e| No::Failed(e.to_string()))?;
        let (exe, args) = (HSTRING::from(exe.as_os_str()), HSTRING::from(format!("{FLAG} {}", core::order(all))));
        let folder = HSTRING::from(util::system("").as_os_str());
        unsafe {
            let mut i = SHELLEXECUTEINFOW {
                cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
                lpVerb: windows::core::w!("runas"),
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
}

/// The copy that runs as administrator: does what it was started for, and says how it went. `order` is all it gets to know.
pub fn help(order: &str) -> i32 {
    let Some(all) = core::ordered(order) else { return SENSELESS };
    if !wins::elevated(std::process::id()) {
        return NO_ADMIN;
    }
    // With the password of somebody else, the current user is that somebody.
    let Some(who) = signed_in() else { return NOBODY };
    let mut r = Registry { user: (HKEY_USERS, format!("{who}\\")), ..Default::default() };
    if util::reg_keys(HKEY_USERS, &who).is_empty() {
        return NOBODY;
    }
    if all.iter().filter(|c| core::carry(&mut r, c).is_err()).count() == 0 {
        DONE
    } else {
        REFUSED
    }
}
/// Who is signed in where this program runs, as Windows names them in the registry.
fn signed_in() -> Option<String> {
    let ask = |what| unsafe {
        let (mut p, mut n) = (PWSTR::null(), 0);
        WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, what, &mut p, &mut n).ok()?;
        let s = p.to_string().ok();
        WTSFreeMemory(p.0 as _);
        s.filter(|s| !s.is_empty())
    };
    let name = HSTRING::from(format!("{}\\{}", ask(WTSDomainName)?, ask(WTSUserName)?));
    unsafe {
        let (mut sid, mut n) = ([0u64; 9], 72);
        let (mut domain, mut m, mut kind) = ([0u16; 256], 256, SID_NAME_USE::default());
        let at = PSID(sid.as_mut_ptr() as _);
        LookupAccountNameW(None, &name, Some(at), &mut n, Some(PWSTR(domain.as_mut_ptr())), &mut m, &mut kind).ok()?;
        if kind != SidTypeUser {
            return None;
        }
        let mut s = PWSTR::null();
        ConvertSidToStringSidW(at, &mut s).ok()?;
        let out = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0 as _)));
        out
    }
}

/// The full names of a package for this user, and its folder.
fn packages(e: Extra) -> windows::core::Result<Vec<(String, String)>> {
    let all = PackageManager::new()?.FindPackagesByUserSecurityIdPackageFamilyName(&HSTRING::new(), &HSTRING::from(e.family()))?;
    let folder = |p: &windows::ApplicationModel::Package| p.InstalledLocation().and_then(|l| l.Path()).map(|p| p.to_string()).unwrap_or_default();
    Ok(all.into_iter().filter_map(|p| Some((p.Id().ok()?.FullName().ok()?.to_string(), folder(&p)))).collect())
}
/// Which of the apps this user has, and what they take now.
pub fn extras() -> Vec<(Extra, Option<u64>)> {
    let there: Vec<(Extra, Vec<(String, String)>)> = Extra::ALL.into_iter().filter_map(|e| Some((e, packages(e).ok().filter(|p| !p.is_empty())?))).collect();
    if there.is_empty() {
        return vec![];
    }
    let running = stats::programs();
    there.into_iter().map(|(e, p)| (e, p.iter().filter_map(|p| core::takes(&p.1, &running)).reduce(|a, b| a + b))).collect()
}
/// Remove one of them for this user.
pub fn remove(e: Extra) -> Result<(), String> {
    for (full, _) in packages(e).map_err(|e| e.message())? {
        apps::uninstall(&Remove::Package(full))?;
    }
    match packages(e) {
        Ok(p) if !p.is_empty() => Err(String::new()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A place of its own for both halves of the registry, gone with the test.
    struct Own(Registry, String);
    impl Own {
        fn new(name: &str) -> Own {
            let at = format!(r"Software\SmoothTest-debloat-{name}-{}", std::process::id());
            Own(Registry { user: (HKEY_CURRENT_USER, format!(r"{at}\user\")), machine: (HKEY_CURRENT_USER, format!(r"{at}\machine\")) }, at)
        }
    }
    impl Drop for Own {
        fn drop(&mut self) {
            util::reg_delete_tree(HKEY_CURRENT_USER, &self.1);
        }
    }

    #[test]
    fn values_are_written_and_taken_out() {
        let mut o = Own::new("round");
        for id in Id::ALL {
            assert_eq!(o.0.get(id), Ok(Kept::Is(None)));
            // Nothing there to take out is no mistake.
            o.0.write(id, None).unwrap();
            for n in id.allowed() {
                o.0.write(id, Some(*n)).unwrap();
                assert_eq!(o.0.get(id), Ok(Kept::Is(Some(*n))), "{id:?}");
            }
            o.0.write(id, None).unwrap();
            assert_eq!(o.0.get(id), Ok(Kept::Is(None)));
            let (root, key, name) = o.0.at(id);
            util::reg_set_text(root, &key, name, "1").unwrap();
            assert_eq!(o.0.get(id), Ok(Kept::Odd));
            util::reg_set_bytes(root, &key, name, &[1, 0, 0, 0]).unwrap();
            assert_eq!(o.0.get(id), Ok(Kept::Odd));
        }
    }
    #[test]
    fn the_real_places_are_where_they_belong() {
        // Looks, and changes nothing.
        let r = Registry::default();
        for id in Id::ALL {
            let (root, key, _) = r.at(id);
            assert_eq!((root, key.as_str()), (if id.place().0 == Hive::User { HKEY_CURRENT_USER } else { HKEY_LOCAL_MACHINE }, id.place().1));
            assert!(r.get(id).is_ok(), "{id:?}");
        }
        assert!(windows().build >= 10_240);
    }
    #[test]
    fn whoever_is_signed_in_is_found() {
        // Without a person in front of it there is nobody to find.
        if let Some(who) = signed_in() {
            assert!(who.starts_with("S-1-") && !util::reg_keys(HKEY_USERS, &who).is_empty());
        }
    }
    #[test]
    fn the_helper_does_nothing_for_others_orders() {
        for bad in ["", "ad-id:none:0", r"HKLM\SOFTWARE:none:1", "edge-boost:none:7"] {
            assert_eq!(help(bad), SENSELESS, "{bad}");
        }
        // Never more than looked at here: an administrator who runs the tests would change the real ones.
        if !wins::elevated(std::process::id()) {
            assert_eq!(help("edge-boost:none:0"), NO_ADMIN);
        }
    }
    #[test]
    fn the_apps_can_be_listed() {
        assert!(extras().len() <= Extra::ALL.len());
    }
}
