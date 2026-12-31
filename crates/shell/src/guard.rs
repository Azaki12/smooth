//! A second, tiny process that waits for the first one to end. However that happens, the
//! Windows taskbar comes back.
use crate::kept;
use crate::win::Role;
use smooth_platform::{icons, taskbar, util, vault};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;

/// What a program that has panicked ends with.
pub const PANIC: u32 = 101;

/// Said to a guard that has no taskbar to look after, and only writes down how it ended.
pub const TRIAL: &str = "trial";

/// The guard goes by another name than the program, so that whoever ends everything called `smooth.exe` still gets their taskbar
/// back. It is the same file, and takes no room.
pub fn other_name(exe: &Path) -> PathBuf {
    exe.with_extension("guard.exe")
}
/// The program itself, whatever name this copy goes by.
fn program(me: &Path) -> PathBuf {
    let stem = me.with_extension("");
    if stem.extension().is_some_and(|e| e == "guard") {
        stem.with_extension("exe")
    } else {
        me.into()
    }
}
fn disguised(exe: &Path) -> PathBuf {
    let other = other_name(exe);
    // The one of an earlier version. If it is still busy it will do as well.
    let _ = std::fs::remove_file(&other);
    if std::fs::hard_link(exe, &other).is_ok() || other.exists() {
        other
    } else {
        // Not every disk can do that, and some folders belong to administrators.
        exe.into()
    }
}

fn spawn(exe: &Path, how: &str, pid: u32, trial: bool) -> Option<Child> {
    // Its own process group, so closing a console does not take it along.
    Command::new(exe).args([how, &pid.to_string()]).args(trial.then_some(TRIAL)).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn().ok()
}
pub fn start(trial: bool) {
    let Ok(exe) = std::env::current_exe() else { return };
    let (exe, me) = (disguised(&exe), std::process::id());
    let mut messenger = spawn(&exe, "--guard", me, trial);
    // Somebody has to look after the guard too.
    util::thread("guard", move || {
        let mut in_vain = 0;
        while in_vain < 5 {
            let since = Instant::now();
            let pid = messenger.take().and_then(|mut m| m.wait().ok()?.code()).filter(|p| *p > 0);
            if let Some(pid) = pid {
                ended(pid as u32, Duration::from_millis(INFINITE as u64));
            }
            in_vain = if since.elapsed() < Duration::from_secs(10) { in_vain + 1 } else { 0 };
            std::thread::sleep(Duration::from_millis(200));
            messenger = spawn(&exe, "--guard", me, trial);
        }
    });
}
/// The guard is started by a process that ends at once. That way it belongs to nobody, and
/// "End process tree" in Task Manager does not reach it. The number of the guard is all the process leaves.
pub fn detach(pid: u32, trial: bool) -> u32 {
    std::env::current_exe().ok().and_then(|exe| spawn(&exe, "--watch", pid, trial)).map_or(0, |c| c.id())
}

/// What there is to say about an end nobody has written down: a panic does that itself, but not a fault in a driver.
/// `told`: there is a new report.
fn last_words(code: u32, told: bool) -> Option<String> {
    let name = match code {
        0xC000_0005 => " (access violation)",
        0xC000_00FD => " (stack overflow)",
        0xC000_0374 => " (heap corruption)",
        0xC000_0409 => " (fail fast)",
        // Ctrl+C, or its console was closed.
        0xC000_013A => return None,
        _ => "",
    };
    let bad = code == PANIC || code >= 0xC000_0000;
    (bad && !told).then(|| format!("{} {}\nIt ended with {code:#010X}{name}. Windows has not said more.\n", smooth_core::APP, env!("CARGO_PKG_VERSION")))
}

/// The guard itself.
pub fn watch(pid: u32, trial: bool) {
    let (code, lived, told) = unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            if !trial {
                taskbar::restore_anyway();
            }
            return;
        };
        // Holds almost nothing in memory while it waits.
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        // Not the clock on the wall: somebody may set that right in the meantime.
        let started = Instant::now();
        let reports = || vault::own().stamps(&[kept::CRASH]);
        let before = reports();
        WaitForSingleObject(p, INFINITE);
        let mut code = 0;
        let _ = GetExitCodeProcess(p, &mut code);
        let _ = CloseHandle(p);
        (code, started.elapsed(), reports() != before)
    };
    // First what cannot wait: the next copy may be there already, and looks after the taskbar and the icons itself.
    if !trial && !running() {
        icons::remember();
        taskbar::finish(Duration::from_millis(500));
        // That took a moment, and after an update the next copy comes at once.
        if !running() {
            taskbar::restore_anyway();
        }
    }
    if let Some(t) = last_words(code, told) {
        kept::crashed(t);
    }
    if trial {
        return;
    }
    let second = Duration::from_secs(1);
    std::thread::sleep(second * 2);
    taskbar::settle();
    if !running() {
        icons::settle();
        taskbar::finish(second * 3);
    }
    // Come back after a crash, but not in circles, and not when somebody ended it on purpose.
    if (code == PANIC || code >= 0xC000_0000) && lived > second * 60 {
        if let Ok(exe) = std::env::current_exe() {
            let _ = Command::new(program(&exe)).spawn();
        }
        return;
    }
    // Explorer itself may be down, or just starting. Wait until there is a taskbar to give back,
    // unless another copy has taken over.
    for _ in 0..600 {
        if !taskbar::hidden() || running() {
            break;
        }
        std::thread::sleep(second);
        taskbar::restore();
        if !taskbar::hidden() {
            std::thread::sleep(second * 2);
            taskbar::settle();
        }
    }
}

/// Each data folder has its own instance, in each role.
fn name(role: Role) -> HSTRING {
    let id = util::data_dir().to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let more = match role {
        Role::Shell => "",
        Role::Manager => "-m",
        Role::Widget => "-w",
        Role::Clock => "-c",
        Role::Board => "-b",
        Role::Notes => "-n",
        Role::Battery => "-p",
        Role::Slip(id) => &format!("-s{id}"),
    };
    HSTRING::from(format!("Local\\SmoothShell-{id:016x}{more}"))
}
/// Is there a bar?
pub fn running() -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &name(Role::Shell)).map(|m| CloseHandle(m)).is_ok() }
}
/// `true` when this is the only instance using this data folder in that role.
pub fn alone(role: Role) -> bool {
    unsafe {
        let Ok(m) = CreateMutexW(None, false, &name(role)) else { return false };
        // Kept open until the process ends, but not if it belongs to somebody else: it would outlive them.
        let ours = GetLastError() != ERROR_ALREADY_EXISTS;
        if !ours {
            let _ = CloseHandle(m);
        }
        ours
    }
}
/// Wait for a process to end, but not for longer than that.
pub fn ended(pid: u32, time: Duration) -> bool {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return true };
        let gone = WaitForSingleObject(p, time.as_millis() as u32) == WAIT_OBJECT_0;
        let _ = CloseHandle(p);
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_role_runs_once() {
        let names: std::collections::HashSet<String> = Role::ALL.into_iter().chain([Role::Slip(1), Role::Slip(12)]).map(|r| name(r).to_string()).collect();
        assert_eq!(names.len(), Role::ALL.len() + 2);
        let shell = name(Role::Shell).to_string();
        assert_eq!(shell.len(), "Local\\SmoothShell-".len() + 16, "the one of every version so far: {shell}");
    }
    #[test]
    fn an_end_nobody_wrote_down_is_written_down() {
        let said = last_words(0xC000_0005, false).unwrap();
        assert!(said.starts_with(&format!("{} {}\n", smooth_core::APP, env!("CARGO_PKG_VERSION"))) && said.contains("0xC0000005 (access violation)"), "{said}");
        assert_eq!(last_words(PANIC, true), None, "it has told more itself");
        // It ended as it should, somebody ended it, or its console was closed.
        for code in [0, 1, 0xC000_013A] {
            assert_eq!(last_words(code, false), None, "{code:#x}");
        }
    }
    #[test]
    fn the_guard_goes_by_another_name() {
        let exe = Path::new(r"C:\Some.folder\smooth.exe");
        assert_eq!(other_name(exe), Path::new(r"C:\Some.folder\smooth.guard.exe"));
        assert_eq!((program(&other_name(exe)), program(exe)), (exe.into(), exe.into()));
        let my = Path::new(r"C:\my.smooth.exe");
        assert_eq!((program(&other_name(my)), program(my)), (my.into(), my.into()));

        let dir = std::env::temp_dir().join(format!("smooth-guard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("smooth.exe");
        std::fs::write(&exe, "new").unwrap();
        std::fs::write(other_name(&exe), "old").unwrap();
        assert_eq!(disguised(&exe), other_name(&exe));
        assert_eq!(std::fs::read(other_name(&exe)).unwrap(), b"new", "after an update it is the new one");
        // An earlier guard is still at work.
        use std::os::windows::fs::OpenOptionsExt;
        let busy = std::fs::OpenOptions::new().read(true).share_mode(1).open(other_name(&exe)).unwrap();
        assert_eq!(disguised(&exe), other_name(&exe));
        drop(busy);
        assert_eq!(disguised(&dir.join("none.exe")), dir.join("none.exe"), "rather the same name than no guard");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
