//! Small helpers shared by the other modules.
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Time::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const POWERSHELL: &str = r"WindowsPowerShell\v1.0\powershell.exe";

pub fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}
pub fn id(h: HWND) -> isize {
    h.0 as isize
}
/// Text of a fixed-size, zero-terminated buffer.
pub fn text(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(buf.len())])
}
/// Take over a string allocated by COM.
pub fn take(p: PWSTR) -> String {
    unsafe {
        if p.is_null() {
            return String::new();
        }
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

/// What only this user on this computer has.
pub fn device() -> Vec<u8> {
    use windows::Win32::Security::GetLengthSid;
    let mut out = reg_bytes(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Cryptography", "MachineGuid").unwrap_or_default();
    with_user(|sid| out.extend_from_slice(unsafe { std::slice::from_raw_parts(sid.0 as *const u8, GetLengthSid(sid) as usize) }));
    out
}
/// Who this program runs as, as Windows names them in the registry.
pub fn user_sid() -> Option<String> {
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    with_user(|sid| unsafe {
        let mut s = PWSTR::null();
        ConvertSidToStringSidW(sid, &mut s).ok()?;
        let out = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0 as _)));
        out
    })?
}
fn with_user<R>(f: impl FnOnce(windows::Win32::Security::PSID) -> R) -> Option<R> {
    use windows::Win32::Security::*;
    unsafe {
        let mut out = None;
        let mut t = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).is_ok() {
            // Aligned, for the pointer at its beginning.
            let (mut b, mut n) = ([0u64; 32], 0);
            if GetTokenInformation(t, TokenUser, Some(b.as_mut_ptr() as _), size_of_val(&b) as u32, &mut n).is_ok() {
                out = Some(f((*(b.as_ptr() as *const TOKEN_USER)).User.Sid));
            }
            let _ = CloseHandle(t);
        }
        out
    }
}
/// Where versions before 0.7 kept everything, or `SMOOTH_HOME` for tests and portable use. What is kept now is in `vault`.
pub fn data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("SMOOTH_HOME") {
        return p.into();
    }
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join(smooth_core::APP)
}

/// A program of Windows by its full address. By name alone Windows would look into other folders first, and somebody could
/// have put something there.
pub fn system(name: &str) -> PathBuf {
    let mut b = [0u16; 260];
    let n = unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut b)) } as usize;
    PathBuf::from(if n > 0 { text(&b) } else { r"C:\Windows\System32".into() }).join(name)
}
/// Explorer, which is in the folder above.
pub fn explorer() -> PathBuf {
    let mut b = [0u16; 260];
    let n = unsafe { windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW(Some(&mut b)) } as usize;
    PathBuf::from(if n > 0 { text(&b) } else { r"C:\Windows".into() }).join("explorer.exe")
}
/// Windows and the programs it starts also look for parts of programs in the current folder, and that is often the one with the downloads.
pub fn leave_folder() {
    let _ = std::env::set_current_dir(system(""));
}
/// The folders Windows has for the files of the user. They can be anywhere, and nobody is asked whether they are there.
pub fn own_folders() -> Vec<String> {
    let all = [&FOLDERID_Documents, &FOLDERID_Desktop, &FOLDERID_Downloads, &FOLDERID_Pictures, &FOLDERID_Music, &FOLDERID_Videos, &FOLDERID_SkyDrive];
    all.into_iter().filter_map(|f| unsafe { SHGetKnownFolderPath(f, KF_FLAG_DONT_VERIFY, None) }.ok().map(take)).filter(|p| !p.is_empty()).collect()
}
/// The folder of the user for pictures.
pub fn pictures_dir() -> Option<PathBuf> {
    unsafe { SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None) }.ok().map(|p| take(p).into())
}
pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}
const EPOCH: i64 = 11_644_473_600;
/// Seconds of local time for a moment in UTC, daylight saving included.
pub fn to_local(utc: i64) -> i64 {
    unsafe {
        let t = ((utc + EPOCH) * 10_000_000) as u64;
        let ft = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
        let (mut s, mut l, mut out) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
        if FileTimeToSystemTime(&ft, &mut s).is_err() || SystemTimeToTzSpecificLocalTime(None, &s, &mut l).is_err() || SystemTimeToFileTime(&l, &mut out).is_err() {
            return utc;
        }
        ((out.dwHighDateTime as u64) << 32 | out.dwLowDateTime as u64) as i64 / 10_000_000 - EPOCH
    }
}
/// What time it is in a time zone, given the name Windows has for it. `None`: Windows does not know it.
pub fn in_zone(utc: i64, key: &str) -> Option<i64> {
    thread_local!(static KNOWN: std::cell::RefCell<std::collections::HashMap<String, Option<DYNAMIC_TIME_ZONE_INFORMATION>>> = Default::default());
    let find = || unsafe {
        let mut z = DYNAMIC_TIME_ZONE_INFORMATION::default();
        let mut i = 0;
        while EnumDynamicTimeZoneInformation(i, &mut z) == 0 {
            let len = z.TimeZoneKeyName.iter().position(|c| *c == 0).unwrap_or(z.TimeZoneKeyName.len());
            if String::from_utf16_lossy(&z.TimeZoneKeyName[..len]) == key {
                return Some(z);
            }
            i += 1;
        }
        None
    };
    let zone = KNOWN.with_borrow_mut(|k| *k.entry(key.into()).or_insert_with(find))?;
    unsafe {
        let t = ((utc + EPOCH) * 10_000_000) as u64;
        let ft = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
        let (mut s, mut l, mut out) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
        FileTimeToSystemTime(&ft, &mut s).ok()?;
        SystemTimeToTzSpecificLocalTimeEx(Some(&zone), &s, &mut l).ok()?;
        SystemTimeToFileTime(&l, &mut out).ok()?;
        Some(((out.dwHighDateTime as u64) << 32 | out.dwLowDateTime as u64) as i64 / 10_000_000 - EPOCH)
    }
}
pub fn local_now() -> i64 {
    to_local(now())
}

pub fn reg_u32(root: HKEY, path: &str, name: &str) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(root, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) }.is_ok().then_some(v)
}
pub fn reg_bytes(root: HKEY, path: &str, name: &str) -> Option<Vec<u8>> {
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    unsafe {
        let mut n = 0u32;
        RegGetValueW(root, &path, &name, RRF_RT_ANY, None, None, Some(&mut n)).ok().ok()?;
        let mut v = vec![0u8; n as usize];
        RegGetValueW(root, &path, &name, RRF_RT_ANY, None, Some(v.as_mut_ptr() as _), Some(&mut n)).ok().ok()?;
        v.truncate(n as usize);
        Some(v)
    }
}
/// The names of the keys under a key.
pub fn reg_keys(root: HKEY, path: &str) -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut k).is_ok() {
            // No key has a longer name.
            let (mut b, mut n) = ([0u16; 256], 256);
            while RegEnumKeyExW(k, out.len() as u32, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_ok() {
                out.push(String::from_utf16_lossy(&b[..n as usize]));
                n = 256;
            }
            let _ = RegCloseKey(k);
        }
    }
    out
}
/// The names of the values in a key.
pub fn reg_values(root: HKEY, path: &str) -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut k).is_ok() {
            // The longest name a value can have.
            let mut b = vec![0u16; 16_384];
            let mut n = b.len() as u32;
            while RegEnumValueW(k, out.len() as u32, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_ok() {
                out.push(String::from_utf16_lossy(&b[..n as usize]));
                n = b.len() as u32;
            }
            let _ = RegCloseKey(k);
        }
    }
    out
}
/// How many keys and values are in a key. `None` if it is not there.
pub fn reg_holds(root: HKEY, path: &str) -> Result<Option<(u32, u32)>> {
    unsafe {
        let mut k = HKEY::default();
        match RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut k) {
            ERROR_SUCCESS => {}
            ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => return Ok(None),
            e => return Err(e.into()),
        }
        let (mut keys, mut values) = (0, 0);
        let r = RegQueryInfoKeyW(k, None, None, None, Some(&mut keys), None, None, Some(&mut values), None, None, None, None);
        let _ = RegCloseKey(k);
        r.ok().map(|_| Some((keys, values)))
    }
}
/// A value as it is, with its kind. `None` if there is none, which is not the same as one that cannot be read.
pub fn reg_typed(root: HKEY, path: &str, name: &str) -> Result<Option<(REG_VALUE_TYPE, Vec<u8>)>> {
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    let how = RRF_RT_ANY | RRF_NOEXPAND;
    let (mut kind, mut n) = (REG_VALUE_TYPE::default(), 0u32);
    unsafe {
        match RegGetValueW(root, &path, &name, how, Some(&mut kind), None, Some(&mut n)) {
            ERROR_SUCCESS => {}
            ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => return Ok(None),
            e => return Err(e.into()),
        }
        let mut v = vec![0u8; n as usize];
        RegGetValueW(root, &path, &name, how, Some(&mut kind), Some(v.as_mut_ptr() as _), Some(&mut n)).ok()?;
        v.truncate(n as usize);
        Ok(Some((kind, v)))
    }
}
pub fn reg_text(root: HKEY, path: &str, name: &str) -> Option<String> {
    let b = reg_bytes(root, path, name)?;
    Some(text(&b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()))
}
/// Live host backdrop blur requires Windows 11 (build 22000+).
pub fn win11() -> bool {
    reg_text(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber").and_then(|s| s.parse::<u32>().ok()).is_some_and(|b| b >= 22000)
}
pub fn reg_set_text(root: HKEY, path: &str, name: &str, value: &str) -> Result<()> {
    let v: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name), REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2).ok() }
}
pub fn reg_set_u32(root: HKEY, path: &str, name: &str, value: u32) -> Result<()> {
    unsafe { RegSetKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name), REG_DWORD.0, Some(&value as *const _ as _), 4).ok() }
}
pub fn reg_set_bytes(root: HKEY, path: &str, name: &str, value: &[u8]) -> Result<()> {
    unsafe { RegSetKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name), REG_BINARY.0, Some(value.as_ptr() as _), value.len() as u32).ok() }
}
/// Take a value out and say whether it is gone.
pub fn reg_drop(root: HKEY, path: &str, name: &str) -> Result<()> {
    match unsafe { RegDeleteKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name)) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(()),
        e => Err(e.into()),
    }
}
pub fn reg_delete(root: HKEY, path: &str, name: &str) {
    unsafe {
        let _ = RegDeleteKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name));
    }
}

/// Take a key out if nothing is in it.
pub fn reg_clear(root: HKEY, path: &str) {
    if matches!(reg_holds(root, path), Ok(Some((0, 0)))) {
        // One with keys in it would stay all the same.
        unsafe {
            let _ = RegDeleteKeyW(root, &HSTRING::from(path));
        }
    }
}
/// Removes a key and everything in it.
pub fn reg_delete_tree(root: HKEY, path: &str) {
    unsafe {
        let _ = RegDeleteTreeW(root, &HSTRING::from(path));
    }
}
/// The old eight-letter form of a path, which has no spaces; the path itself where there is none.
pub fn short_path(p: &std::path::Path) -> String {
    let mut b = [0u16; 1024];
    let n = unsafe { windows::Win32::Storage::FileSystem::GetShortPathNameW(&HSTRING::from(p.as_os_str()), Some(&mut b)) } as usize;
    let long = p.to_string_lossy();
    if n == 0 || n >= b.len() || !long.contains(' ') {
        long.into_owned()
    } else {
        text(&b[..n])
    }
}

/// Whether decimals are written with a comma, as the region settings of Windows have it.
pub fn decimal_comma() -> bool {
    reg_text(HKEY_CURRENT_USER, r"Control Panel\International", "sDecimal").is_some_and(|d| d == ",")
}

/// Choices the user made in Windows that the shell follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemLook {
    pub dark: bool,
    pub transparency: bool,
    pub animations: bool,
    pub h24: bool,
    /// The language Windows is in, one of `i18n::locales`.
    pub language: &'static str,
    /// The accent colour of Windows as `0xrrggbb`. Programs with moving wallpapers can keep it in step with the picture.
    pub accent: Option<u32>,
}
/// The language Windows shows itself in, such as `pl-PL`. The region is set on its own there and says nothing about it.
fn ui_language() -> String {
    language_name(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() })
}
fn language_name(id: u16) -> String {
    let mut name = [0u16; 85];
    unsafe { windows::Win32::Globalization::LCIDToLocaleName(id as u32, Some(&mut name), 0) };
    text(&name)
}
/// The languages of the keyboards the user can switch between.
pub fn typed_languages() -> Vec<String> {
    let mut all = [windows::Win32::UI::Input::KeyboardAndMouse::HKL::default(); 32];
    let n = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutList(Some(&mut all)) };
    all.iter().take(n.max(0) as usize).map(|k| language_name(k.0 as usize as u16)).collect()
}
/// How the region writes a date in short, such as `dd/MM/yyyy`.
pub fn short_date() -> String {
    reg_text(HKEY_CURRENT_USER, r"Control Panel\International", "sShortDate").unwrap_or_default()
}
/// How many lines one notch of the wheel is to scroll, as set in Windows; `u32::MAX` is a whole page.
pub fn wheel_lines() -> u32 {
    let mut n = 3u32;
    let _ = unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some(&mut n as *mut _ as _), Default::default()) };
    n
}
pub fn system_look() -> SystemLook {
    const P: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    unsafe {
        let mut anim = BOOL(1);
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut anim as *mut _ as _), Default::default());
        let h24 = reg_text(HKEY_CURRENT_USER, r"Control Panel\International", "sShortTime").is_none_or(|f| f.contains('H'));
        SystemLook {
            dark: reg_u32(HKEY_CURRENT_USER, P, "SystemUsesLightTheme") != Some(1),
            transparency: reg_u32(HKEY_CURRENT_USER, P, "EnableTransparency") != Some(0),
            animations: anim.as_bool(),
            h24,
            language: smooth_core::i18n::detect(&ui_language()),
            // Kept as 0xaabbggrr.
            accent: reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\DWM", "AccentColor").map(|c| c.swap_bytes() >> 8),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub id: isize,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: f32,
    pub primary: bool,
}
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        unsafe {
            let out = &mut *(l.0 as *mut Vec<Monitor>);
            let mut i = MONITORINFOEXW::default();
            i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(m, &mut i as *mut _ as _).as_bool() {
                let (mut dx, mut dy) = (96, 96);
                let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
                let r = i.monitorInfo.rcMonitor;
                out.push(Monitor {
                    id: m.0 as isize,
                    name: text(&i.szDevice),
                    x: r.left,
                    y: r.top,
                    w: r.right - r.left,
                    h: r.bottom - r.top,
                    scale: dx as f32 / 96.0,
                    primary: i.monitorInfo.dwFlags & 1 != 0,
                });
            }
            true.into()
        }
    }
    let mut v: Vec<Monitor> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut v as *mut _ as isize));
    }
    v.sort_by_key(|m| (!m.primary, m.x, m.y));
    v
}
pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}
/// Whether a key was pressed since this was last asked, whoever has the keyboard.
pub fn pressed(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) != 0 }
}
/// The monitor most of a window is on.
pub fn monitor_of(h: isize) -> isize {
    unsafe { MonitorFromWindow(hwnd(h), MONITOR_DEFAULTTONULL).0 as isize }
}
pub fn monitor_at(x: i32, y: i32) -> isize {
    unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST).0 as isize }
}

/// Open anything the shell can open: a path, a link, `ms-settings:` pages.
pub fn open(target: &str) -> bool {
    // Who says no to the question of Windows knows that nothing was opened.
    run(target, "", false) || unsafe { GetLastError() } == ERROR_CANCELLED
}
/// Where a program begins: in its own folder, or in that of the user, as with Explorer. This one sits in the folder of Windows, where it could not
/// write anything.
fn folder_for(target: &str) -> String {
    let own = std::path::Path::new(target).parent().filter(|p| p.is_absolute() && p.is_dir()).map(Into::into);
    own.or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from)).unwrap_or_default().to_string_lossy().into_owned()
}
pub fn run(target: &str, args: &str, admin: bool) -> bool {
    let dir = folder_for(target);
    unsafe {
        let r = ShellExecuteW(None, if admin { w!("runas") } else { w!("open") }, &HSTRING::from(target), &HSTRING::from(args), &HSTRING::from(dir), SW_SHOWNORMAL);
        r.0 as isize > 32
    }
}
/// Open a file with the program that changes such files.
pub fn edit(path: &str) -> bool {
    unsafe { ShellExecuteW(None, w!("edit"), &HSTRING::from(path), None, &HSTRING::from(folder_for(path)), SW_SHOWNORMAL).0 as isize > 32 }
}
/// Show a file selected in its folder.
pub fn reveal(path: &str) {
    run(&explorer().to_string_lossy(), &format!("/select,\"{path}\""), false);
}

/// Bring a window to the front and give it the keyboard.
pub fn foreground(w: HWND) {
    unsafe {
        // Windows grants the right to do so to whoever sent the last input. While some games run it takes no input from
        // programs; then only the way Alt+Tab goes is open.
        let nothing = [INPUT { r#type: INPUT_MOUSE, ..Default::default() }];
        if SendInput(&nothing, size_of::<INPUT>() as i32) == 1 {
            let _ = SetForegroundWindow(w);
        } else {
            SwitchToThisWindow(w, true);
        }
    }
}

pub fn thread(name: &str, f: impl FnOnce() + Send + 'static) {
    thread_for(name, 512, f);
}
/// The same with so many kilobytes for what calls itself again and again.
pub fn thread_for(name: &str, stack: usize, f: impl FnOnce() + Send + 'static) {
    let r = std::thread::Builder::new().name(name.into()).stack_size(stack * 1024).spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        f();
    });
    if let Err(e) = r {
        eprintln!("cannot start a thread: {e}");
    }
}

pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        r.ok()?;
        Some(String::from_utf16_lossy(&b[..n as usize]))
    }
}
/// What Windows trusts a process with, and whether it is an app in a container. `None` if it does not say.
pub fn standing(pid: u32) -> Option<(u32, bool)> {
    use windows::Win32::Security::*;
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut t = HANDLE::default();
        let r = OpenProcessToken(p, TOKEN_QUERY, &mut t);
        let _ = CloseHandle(p);
        r.ok()?;
        // Aligned, for the pointer at its beginning.
        let (mut b, mut apart, mut n) = ([0u64; 16], 0u32, 0);
        let level = GetTokenInformation(t, TokenIntegrityLevel, Some(b.as_mut_ptr() as _), size_of_val(&b) as u32, &mut n).is_ok().then(|| {
            let sid = (*(b.as_ptr() as *const TOKEN_MANDATORY_LABEL)).Label.Sid;
            *GetSidSubAuthority(sid, *GetSidSubAuthorityCount(sid) as u32 - 1)
        });
        let known = GetTokenInformation(t, TokenIsAppContainer, Some(&mut apart as *mut _ as _), 4, &mut n).is_ok();
        let _ = CloseHandle(t);
        level.filter(|_| known).map(|l| (l, apart != 0))
    }
}
/// When a process began, in seconds since 1970.
pub fn process_began(pid: u32) -> Option<i64> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut at, mut end, mut kernel, mut user) = Default::default();
        let r = windows::Win32::System::Threading::GetProcessTimes(p, &mut at, &mut end, &mut kernel, &mut user);
        let _ = CloseHandle(p);
        r.ok()?;
        let t = (at.dwHighDateTime as i64) << 32 | at.dwLowDateTime as i64;
        Some(t / 10_000_000 - 11_644_473_600)
    }
}
/// SHA-256 in small hexadecimal letters; empty if Windows cannot say.
pub fn sha256(b: &[u8]) -> String {
    use windows::Win32::Security::Cryptography::*;
    let mut sum = [0u8; 32];
    let ok = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut sum) }.is_ok();
    sum.iter().filter(|_| ok).map(|b| format!("{b:02x}")).collect()
}
pub fn file_stem(path: &str) -> String {
    std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Seconds since the last key press or mouse move.
pub fn idle_seconds() -> u32 {
    unsafe {
        let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let _ = GetLastInputInfo(&mut i);
        windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(i.dwTime) / 1000
    }
}

pub fn user_name() -> String {
    use windows::Win32::Security::Authentication::Identity::*;
    unsafe {
        let (mut b, mut n) = ([0u16; 256], 256u32);
        if GetUserNameExW(NameDisplay, Some(PWSTR(b.as_mut_ptr())), &mut n) && n > 0 {
            return text(&b);
        }
    }
    std::env::var("USERNAME").unwrap_or_default()
}

pub mod session {
    //! Lock, sleep, sign out, restart, shut down.
    use windows::core::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::Security::*;
    use windows::Win32::System::Power::*;
    use windows::Win32::System::Shutdown::*;
    use windows::Win32::System::Threading::*;

    pub fn lock() {
        unsafe {
            let _ = LockWorkStation();
        }
    }
    pub fn sign_out() {
        unsafe {
            let _ = ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED);
        }
    }
    fn allow() -> Result<()> {
        unsafe {
            let mut t = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut t)?;
            let mut p = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
            LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut p.Privileges[0].Luid)?;
            p.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
            let r = AdjustTokenPrivileges(t, false, Some(&p), 0, None, None);
            let _ = CloseHandle(t);
            r
        }
    }
    pub fn sleep() {
        let _ = allow();
        std::thread::spawn(|| unsafe { SetSuspendState(false, false, false) });
    }
    pub fn restart() {
        let _ = allow();
        unsafe {
            let _ = ExitWindowsEx(EWX_REBOOT | EWX_RESTARTAPPS, SHTDN_REASON_FLAG_PLANNED);
        }
    }
    pub fn shut_down() {
        let _ = allow();
        unsafe {
            let _ = ExitWindowsEx(EWX_POWEROFF | EWX_HYBRID_SHUTDOWN, SHTDN_REASON_FLAG_PLANNED);
        }
    }
}

/// Hand memory that was freed, but kept at hand by the heaps, back to the system.
pub fn give_back() {
    use windows::Win32::System::Memory::*;
    use windows::Win32::System::SystemServices::*;
    let how = HEAP_OPTIMIZE_RESOURCES_INFORMATION { Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, Flags: 0 };
    unsafe {
        let _ = HeapSetInformation(None, HeapOptimizeResources, Some(&how as *const _ as _), size_of_val(&how));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_process_knows_when_it_began() {
        let t = super::process_began(std::process::id()).unwrap();
        assert!((super::now() - t).abs() < 3600, "{t}");
        assert_eq!(super::process_began(0), None);
    }
    #[test]
    fn knows_the_language_of_windows() {
        let name = super::ui_language();
        assert!(name.len() >= 2 && name.is_ascii(), "{name}");
    }
    #[test]
    fn a_device_is_the_same_tomorrow() {
        let d = super::device();
        assert!(d.len() > 80, "{}", d.len());
        assert_eq!(d, super::device());
    }
    #[test]
    fn programs_of_windows_have_an_address() {
        for p in [super::system("cmd.exe"), super::system("ping.exe"), super::system("DisplaySwitch.exe"), super::system(super::POWERSHELL), super::explorer()] {
            assert!(p.is_absolute() && p.is_file(), "{p:?}");
        }
    }
    #[test]
    fn the_folders_of_the_user_are_whole_paths() {
        let all = super::own_folders();
        assert!(all.len() >= 6 && all.iter().all(|p| std::path::Path::new(p).is_absolute()), "{}", all.len());
    }
    #[test]
    fn programs_begin_where_they_can_write() {
        let home = std::env::var("USERPROFILE").unwrap();
        for t in ["notepad", "https://example.com/a", "..\\a.exe", r"shell:AppsFolder\Some.App!App", ""] {
            assert_eq!(super::folder_for(t), home, "{t}");
        }
        assert_eq!(super::folder_for(&super::system("cmd.exe").to_string_lossy()), super::system("").to_string_lossy().trim_end_matches('\\'));
    }
    #[test]
    fn a_process_has_a_standing() {
        let (level, apart) = super::standing(std::process::id()).unwrap();
        assert!(level >= 0x1000 && !apart, "{level:x}");
        assert_eq!(super::standing(0), None);
    }
    #[test]
    fn sums() {
        assert_eq!(super::sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}

#[cfg(test)]
mod zones {
    use super::in_zone;
    #[test]
    fn windows_knows_the_zone_of_every_city() {
        for z in smooth_core::cities::zones() {
            assert!(in_zone(1_700_000_000, &z).is_some(), "{z}");
        }
        assert_eq!(in_zone(1_700_000_000, "Tokyo Standard Time"), Some(1_700_000_000 + 9 * 3600));
        // With the summer time of there.
        assert_eq!(in_zone(1_720_000_000, "GMT Standard Time"), Some(1_720_000_000 + 3600));
        assert_eq!(in_zone(1_700_000_000, "Atlantis Standard Time"), None);
    }
}
