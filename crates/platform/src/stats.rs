//! Processor, memory, disks, network traffic. Read only while something shows them.
use crate::gpu::{Gpu, Meter};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::DeviceIoControl;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Disk {
    /// `\0`: it has none, and is reached through a folder.
    pub letter: char,
    /// That folder.
    pub path: String,
    /// What Windows calls it then.
    pub volume: String,
    pub label: String,
    pub free: u64,
    /// 0: nobody can look into it, because it is locked or has no format Windows knows.
    pub total: u64,
    /// How much of the time the drive it is on was at work, 0–1.
    pub busy: f32,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Stats {
    /// 0–1.
    pub cpu: f32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub disks: Vec<Disk>,
    /// Bytes per second.
    pub down: f64,
    pub up: f64,
    /// Every graphics card. A portable computer often has two.
    pub gpus: Vec<Gpu>,
}
/// What the hungriest programs are hungry for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Cpu,
    Memory,
    Gpu,
}
impl Stats {
    /// The load of the one that is at work.
    pub fn gpu(&self) -> f32 {
        self.gpus.iter().map(|g| g.load).fold(0.0, f32::max)
    }
    /// The disk to tell about where there is room for only one.
    pub fn disk(&self) -> Option<&Disk> {
        self.disks.iter().find(|d| d.total > 0)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Process {
    pub exe: String,
    /// Its part of the processor, or of the graphics card if that was asked for.
    pub cpu: f32,
    pub memory: u64,
}

#[derive(Default)]
pub struct Sampler {
    cpu: (u64, u64),
    net: Option<(Traffic, Instant)>,
    /// Idle time and clock of each drive, by its number.
    drives: HashMap<u32, (i64, i64)>,
    /// `(creation_time, kernel + user)` per PID for `top()`.
    per_process: HashMap<u32, (u64, u64)>,
    process_total: u64,
    top_at: Option<Instant>,
    /// `Some(None)`: there is nothing to read here.
    gpu: Option<Option<Meter>>,
    gpu_by_process: HashMap<u32, f32>,
}

fn ft(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}
fn cpu_times() -> (u64, u64) {
    let (mut i, mut k, mut u) = Default::default();
    unsafe {
        let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u));
    }
    // Kernel time includes idle time.
    (ft(i), ft(k) + ft(u))
}

impl Sampler {
    pub fn sample(&mut self, disks: bool, disk_activity: bool, gpu: bool) -> Stats {
        let (idle, total) = cpu_times();
        let (di, dt) = (idle.saturating_sub(self.cpu.0), total.saturating_sub(self.cpu.1));
        let first = self.cpu.1 == 0;
        self.cpu = (idle, total);
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe {
            let _ = GlobalMemoryStatusEx(&mut m);
        }
        let (here, now) = (traffic(), Instant::now());
        let was = std::mem::replace(&mut self.net, here.map(|t| (t, now)));
        let (down, up) = here.zip(was).map_or((0.0, 0.0), |(t, (was, at))| speed(was, t, (now - at).as_secs_f64()));
        let mut list = if disks { self::disks() } else { vec![] };
        if disk_activity && !list.is_empty() {
            self.activity(&mut list);
        } else {
            self.drives.clear();
        }
        if !gpu {
            self.gpu = None;
        }
        let meter = gpu.then(|| self.gpu.get_or_insert_with(Meter::new).as_mut()).flatten();
        let (gpus, by_process) = meter.map(Meter::sample).unwrap_or_default();
        self.gpu_by_process = by_process;
        Stats { cpu: if first || dt == 0 { 0.0 } else { 1.0 - di as f32 / dt as f32 }, mem_used: m.ullTotalPhys - m.ullAvailPhys, mem_total: m.ullTotalPhys, disks: list, down, up, gpus }
    }

    /// Partitions of one drive share its activity, as in Task Manager.
    fn activity(&mut self, disks: &mut [Disk]) {
        let mut seen = std::collections::HashMap::new();
        for d in disks {
            let Some(n) = drive(d) else { continue };
            let Some(now) = seen.get(&n).copied().or_else(|| drive_times(n)) else { continue };
            seen.insert(n, now);
            d.busy = self.drives.get(&n).map_or(0.0, |was| busy(*was, now));
        }
        self.drives = seen;
    }

    /// Drop cached per-process timings so reopening the widget starts fresh.
    pub fn clear_top(&mut self) {
        self.per_process.clear();
        self.process_total = 0;
        self.top_at = None;
    }

    /// The hungriest programs, processes of one program added together.
    pub fn top(&mut self, n: usize, by: By) -> Vec<Process> {
        let now = Instant::now();
        // When the widget was closed (e.g. with no stats island on the bar), old deltas are stale.
        if self.top_at.is_some_and(|t| now.saturating_duration_since(t) > Duration::from_secs(5)) {
            self.clear_top();
        }
        let mut by_exe: HashMap<String, (f32, u64)> = HashMap::new();
        let mut seen = HashMap::with_capacity(self.per_process.len());
        let (_, total) = cpu_times();
        let dt = total.saturating_sub(self.process_total).max(1);
        let mut buf = [0u16; 1024];
        unsafe {
            let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return vec![] };
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(s, &mut e).is_ok();
            while more {
                let pid = e.th32ProcessID;
                if let Some(p) = (pid > 4).then(|| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()).flatten() {
                    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
                    let _ = GetProcessMemoryInfo(p, &mut c as *mut _ as _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32);
                    let (mut a, mut b, mut k, mut u) = Default::default();
                    let _ = GetProcessTimes(p, &mut a, &mut b, &mut k, &mut u);
                    let mut len = buf.len() as u32;
                    let exe = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).map(|_| String::from_utf16_lossy(&buf[..len as usize])).unwrap_or_default();
                    let _ = CloseHandle(p);
                    let (created, used) = (ft(a), ft(k) + ft(u));
                    let cpu = match by {
                        By::Gpu => self.gpu_by_process.get(&pid).copied().unwrap_or(0.0),
                        _ => process_cpu(self.per_process.get(&pid).copied(), created, used, dt),
                    };
                    seen.insert(pid, (created, used));
                    if !exe.is_empty() {
                        let entry = by_exe.entry(exe).or_insert((0.0, 0));
                        entry.0 += cpu;
                        entry.1 += c.PrivateUsage as u64;
                    }
                }
                more = Process32NextW(s, &mut e).is_ok();
            }
            let _ = CloseHandle(s);
        }
        self.per_process = seen;
        self.process_total = total;
        self.top_at = Some(now);
        let mut out: Vec<Process> = by_exe.into_iter().map(|(exe, (cpu, memory))| Process { exe, cpu, memory }).collect();
        if by == By::Memory {
            out.sort_by_key(|p| std::cmp::Reverse(p.memory));
        } else {
            out.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)));
        }
        out.truncate(n);
        out
    }
}

fn process_cpu(old: Option<(u64, u64)>, created: u64, used: u64, dt: u64) -> f32 {
    match old {
        // Ignore a reused PID so a new process does not inherit an old one's CPU delta.
        Some((old_created, old_used)) if old_created == created && dt > 0 => used.saturating_sub(old_used) as f32 / dt as f32,
        _ => 0.0,
    }
}

/// What has come in and gone out since the adapter with that number was switched on.
type Traffic = (u32, u64, u64);
/// Bytes per second between two readings. Two adapters have nothing to do with each other.
fn speed(was: Traffic, now: Traffic, secs: f64) -> (f64, f64) {
    if was.0 != now.0 {
        return (0.0, 0.0);
    }
    let rate = |a: u64, b: u64| b.saturating_sub(a) as f64 / secs.max(0.001);
    (rate(was.1, now.1), rate(was.2, now.2))
}
/// `None`: there is no way to the internet.
fn traffic() -> Option<Traffic> {
    unsafe {
        // Only the interface that leads to the internet; virtual ones would count twice.
        let mut i = 0u32;
        if GetBestInterface(u32::from_le_bytes([1, 1, 1, 1]), &mut i) != 0 {
            return None;
        }
        let mut row = MIB_IF_ROW2 { InterfaceIndex: i, ..Default::default() };
        if GetIfEntry2(&mut row).is_err() {
            return None;
        }
        Some((i, row.InOctets, row.OutOctets))
    }
}

/// The part of the time between two readings of (idle time, clock) that was not idle.
fn busy(was: (i64, i64), now: (i64, i64)) -> f32 {
    let (idle, time) = (now.0 - was.0, now.1 - was.1);
    if time <= 0 {
        return 0.0;
    }
    (1.0 - idle as f64 / time as f64).clamp(0.0, 1.0) as f32
}
/// Ask a drive something that needs no rights and does not wake it up.
fn ask<T: Default>(path: &str, code: u32) -> Option<T> {
    unsafe {
        let h = CreateFileW(&HSTRING::from(path), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok()?;
        let (mut out, mut n) = (T::default(), 0u32);
        let done = DeviceIoControl(h, code, None, 0, Some(&mut out as *mut T as _), size_of::<T>() as u32, Some(&mut n), None);
        let _ = CloseHandle(h);
        done.ok().map(|_| out)
    }
}
/// The number of the drive it is on. A volume over several drives has none.
fn drive(d: &Disk) -> Option<u32> {
    let device = if d.volume.is_empty() { format!(r"\\.\{}:", d.letter) } else { d.volume.trim_end_matches('\\').into() };
    ask::<STORAGE_DEVICE_NUMBER>(&device, IOCTL_STORAGE_GET_DEVICE_NUMBER).map(|d| d.DeviceNumber)
}
fn drive_times(n: u32) -> Option<(i64, i64)> {
    ask::<DISK_PERFORMANCE>(&format!(r"\\.\PhysicalDrive{n}"), IOCTL_DISK_PERFORMANCE).map(|p| (p.IdleTime, p.QueryTime))
}

const REMOVABLE: u32 = 2;
const FIXED: u32 = 3;
/// Whether a kind of drive is worth telling about. One in the network may take its time to answer, and a disc is always full.
fn shown(kind: u32) -> bool {
    matches!(kind, REMOVABLE | FIXED)
}
fn letters(wanted: impl Fn(u32) -> bool) -> Vec<char> {
    let mask = unsafe { GetLogicalDrives() };
    let letters = (0..26u32).filter(|i| mask & (1 << i) != 0).map(|i| (b'A' + i as u8) as char);
    letters.filter(|l| wanted(unsafe { GetDriveTypeW(&HSTRING::from(format!("{l}:\\"))) })).collect()
}
/// The letters of the disks that are built in, or behave like it.
pub(crate) fn fixed() -> Vec<char> {
    letters(|k| k == FIXED)
}
/// A reader without a card, or a drive without a disc. There is nothing to tell about it.
fn vacant(e: &Error) -> bool {
    [ERROR_NOT_READY, ERROR_NO_MEDIA_IN_DRIVE].iter().any(|n| e.code() == n.to_hresult())
}
/// The names in a list where each ends with a zero and the list with another one.
fn names(list: &[u16]) -> Vec<String> {
    list.split(|c| *c == 0).take_while(|n| !n.is_empty()).map(String::from_utf16_lossy).collect()
}
/// The folder a volume is reached through if it has no letter. One with neither is a hidden partition of Windows itself.
fn folder(places: &[String]) -> Option<&String> {
    let letter = |p: &String| p.len() <= 3;
    places.first().filter(|_| !places.iter().any(letter))
}
/// Volumes without a letter, with the folder each one is in.
fn in_folders() -> Vec<(String, String)> {
    let mut all = vec![];
    let mut name = [0u16; 64];
    unsafe {
        let Ok(h) = FindFirstVolumeW(&mut name) else { return all };
        loop {
            let volume = crate::util::text(&name);
            let mut list = vec![0u16; 1024];
            let mut n = 0;
            let v = HSTRING::from(&volume);
            if shown(GetDriveTypeW(&v)) && GetVolumePathNamesForVolumeNameW(&v, Some(&mut list), &mut n).is_ok() {
                all.extend(folder(&names(&list)).map(|f| (f.clone(), volume)));
            }
            name.fill(0);
            if FindNextVolumeW(h, &mut name).is_err() {
                break;
            }
        }
        let _ = FindVolumeClose(h);
    }
    all.sort();
    all
}
/// Every partition somebody can get to: what is built in first, then what is in folders, then sticks and cards.
pub fn disks() -> Vec<Disk> {
    // An empty card reader is no reason for a message from Windows.
    unsafe {
        let _ = SetThreadErrorMode(SEM_FAILCRITICALERRORS, None);
    }
    let lettered = |all: Vec<char>| all.into_iter().map(|letter| Disk { letter, ..Default::default() });
    let mounted = in_folders().into_iter().map(|(path, volume)| Disk { path, volume, ..Default::default() });
    let all = lettered(fixed()).chain(mounted).chain(lettered(letters(|k| shown(k) && k != FIXED)));
    all.filter_map(|mut d| unsafe {
        let root = HSTRING::from(if d.path.is_empty() { format!("{}:\\", d.letter) } else { d.path.clone() });
        if let Err(e) = GetDiskFreeSpaceExW(&root, Some(&mut d.free), Some(&mut d.total), None) {
            // It is there, and somebody may look for it in the list.
            (d.free, d.total) = (0, 0);
            return (!vacant(&e)).then_some(d);
        }
        let mut b = [0u16; 64];
        let _ = GetVolumeInformationW(&root, Some(&mut b), None, None, None, None);
        d.label = crate::util::text(&b);
        (d.total > 0).then_some(d)
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sticks_and_cards_count_as_disks_too() {
        // As `GetDriveTypeW` numbers them: unknown, no such drive, removable, fixed, network, disc, memory.
        assert_eq!((0..7).filter(|k| shown(*k)).collect::<Vec<_>>(), [2, 3]);
    }
    #[test]
    fn a_locked_partition_is_there_and_an_empty_reader_is_not() {
        let e = |code: u32| Error::from_hresult(HRESULT(code as i32));
        assert!(vacant(&e(0x8007_0015)) && vacant(&e(0x8007_0458)));
        // Locked by BitLocker, and without a format Windows knows.
        assert!(!vacant(&e(0x8031_0000)) && !vacant(&e(0x8007_03ED)));
        let one = |total| Disk { letter: 'C', total, ..Default::default() };
        let s = Stats { disks: vec![one(0), one(5)], ..Default::default() };
        assert_eq!(s.disk().map(|d| d.total), Some(5));
    }
    #[test]
    fn a_partition_in_a_folder_is_found_there() {
        let list: Vec<u16> = "C:\\Data\\\0D:\\\0\0rest".encode_utf16().collect();
        let all = names(&list);
        assert_eq!(all, [r"C:\Data\", r"D:\"]);
        assert_eq!(folder(&all), None, "it has a letter too, and is in the list already");
        assert_eq!(folder(&all[..1]), Some(&all[0]));
        assert_eq!(folder(&[]), None, "a hidden one");
        // Whatever this computer has: each one once, and each with a place.
        let real = disks();
        assert!(real.iter().any(|d| d.total > 0));
        assert!(real.iter().all(|d| (d.letter == '\0') != d.path.is_empty()), "{real:?}");
    }
    #[test]
    fn coming_back_online_is_no_download() {
        assert_eq!(speed((4, 1000, 50), (4, 3000, 150), 2.0), (1000.0, 50.0));
        // From the cable to Wi-Fi, and after an adapter began to count again.
        assert_eq!(speed((4, 1000, 50), (7, 9_000_000_000, 8), 2.0), (0.0, 0.0));
        assert_eq!(speed((4, 1000, 50), (4, 10, 5), 2.0), (0.0, 0.0));
        // Offline for a while: the first reading after that has nothing to be compared with.
        let mut s = Sampler { net: None, ..Default::default() };
        let first = s.sample(false, false, false);
        assert_eq!((first.down, first.up), (0.0, 0.0));
    }
    #[test]
    fn activity_is_the_time_not_idle() {
        assert_eq!(busy((0, 0), (75, 100)), 0.25);
        assert_eq!(busy((50, 100), (50, 200)), 1.0);
        // The two clocks are not read at the very same moment.
        assert_eq!(busy((0, 0), (101, 100)), 0.0);
        assert_eq!(busy((10, 100), (10, 100)), 0.0);
        // After a drive was taken out and another has its number.
        assert_eq!(busy((500, 900), (1, 2)), 0.0);
    }
    #[test]
    fn process_cpu_ignores_reused_pids_and_clears_state() {
        assert_eq!(process_cpu(None, 10, 50, 100), 0.0);
        assert_eq!(process_cpu(Some((10, 20)), 10, 45, 100), 0.25);
        assert_eq!(process_cpu(Some((10, 20)), 99, 45, 100), 0.0);
        let mut s = Sampler { process_total: 123, top_at: Some(Instant::now()), ..Default::default() };
        s.per_process.insert(42, (10, 20));
        s.clear_top();
        assert!(s.per_process.is_empty());
        assert_eq!(s.process_total, 0);
        assert!(s.top_at.is_none());
    }
    #[test]
    fn sample_skips_disks_and_clears_drive_history_when_unused() {
        let mut s = Sampler::default();
        s.drives.insert(0, (10, 20));
        let out = s.sample(false, false, false);
        assert!(out.disks.is_empty());
        assert!(s.drives.is_empty());
    }
}
