//! Processor, memory, disks, network traffic. Read only while something shows them.
use crate::gpu::{Gpu, Meter};
use smooth_core::startup::Running;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Wdk::System::Threading::{NtQueryInformationProcess, PROCESSINFOCLASS};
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
    Network,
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
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Process {
    /// Empty: one that does not let anybody look into it.
    pub exe: String,
    /// Which service it is, if it is one. Empty too: nobody knows.
    pub service: String,
    /// Its part of the processor, or of the graphics card if that was asked for.
    pub cpu: f32,
    pub memory: u64,
    /// Bytes per second.
    pub down: f64,
    pub up: f64,
}

#[derive(Default)]
pub struct Sampler {
    cpu: (u64, u64),
    /// Down and up, as it was told last.
    rate: Rate,
    /// What each process has moved, and when that was read.
    moved: Option<(HashMap<u32, Moved>, Instant)>,
    /// What was told about the programs then.
    movers: HashMap<Who, Rate>,
    /// When somebody last wanted to know about them.
    asked: Option<Instant>,
    /// How much every process had worked then.
    work: HashMap<u32, (u64, String)>,
    /// Those that were connected not long ago.
    linked: HashMap<u32, Instant>,
    /// Which services there are, and when that was read.
    services: Option<(HashMap<u32, Vec<String>>, Instant)>,
    net: Option<(Traffic, Instant)>,
    parcels: Option<Parcels>,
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
        let now = Instant::now();
        if self.net.is_none_or(|(_, at)| now - at >= SHORT) {
            let here = traffic();
            let was = std::mem::replace(&mut self.net, here.map(|t| (t, now)));
            let all = here.zip(was).map_or((0.0, 0.0), |(t, (was, at))| speed(was, t, (now - at).as_secs_f64()));
            let parcels = here.map(|t| parcels(t.0));
            let was = std::mem::replace(&mut self.parcels, parcels);
            self.rate = self.own(all, was.zip(parcels).map_or(0.0, |(was, now)| foreign(was, now)), now);
        }
        let (down, up) = self.rate;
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
        self.moved = None;
        self.movers.clear();
        self.asked = None;
    }

    /// What this computer has of `all`. It may be the way to the internet for others, whose traffic comes in and goes out again here:
    /// `foreign` is the part of what comes in that was not meant for it.
    fn own(&mut self, all: Rate, foreign: f64, now: Instant) -> Rate {
        let on = all.0 * foreign;
        let all = (all.0 - on, (all.1 - on).max(0.0));
        let asked = self.asked.is_some_and(|t| now - t < RECENT);
        // What only passes comes in and goes out alike. If there is nothing like that, nobody has to be asked.
        let both = all.0.min(all.1);
        if !(asked || both > PASSING) || !counts_network() {
            self.moved = None;
            return all;
        }
        let mut here = moved();
        let was = self.moved.take().filter(|m| now.saturating_duration_since(m.1) < RECENT);
        let links = connections();
        self.linked.retain(|_, t| now.saturating_duration_since(*t) < LINKED);
        self.linked.extend(links.iter().filter(|l| !l.1).map(|l| (l.0, now)));
        let mut own = (all.0 - both, all.1 - both);
        if asked {
            self.name(&mut here, now);
        }
        if let Some((was, at)) = &was {
            let by = used(was, &here, &at_home(&links), all, (now - *at).as_secs_f64());
            own = without_passing(all, sum(&by));
            if asked {
                let work = crate::services::work();
                let connected = self.linked.keys().copied().collect();
                let services = self.services.as_ref().map(|s| &s.0);
                let rest = crate::services::busiest(&self.work, &work, &connected, |p| here.contains_key(&p), services.unwrap_or(&HashMap::new()));
                self.movers = shares(by, own, rest, &self.movers);
                self.work = work;
            }
        } else {
            self.movers.clear();
        }
        self.moved = Some((here, now));
        own
    }
    /// Say which service it is where many of them run from one file.
    fn name(&mut self, all: &mut HashMap<u32, Moved>, now: Instant) {
        if self.services.as_ref().is_none_or(|s| now.saturating_duration_since(s.1) > LINKED) {
            self.services = Some((crate::services::running(), now));
        }
        let Some((services, _)) = &self.services else { return };
        for (pid, m) in all.iter_mut().filter(|(_, m)| m.exe.to_ascii_lowercase().ends_with(r"\svchost.exe")) {
            m.service = services.get(pid).map(|s| s.iter().take(2).cloned().collect::<Vec<_>>().join(", ")).unwrap_or_default();
        }
    }

    /// Who uses the network the most, processes of one program added together. To be asked after `sample`, which reads it from the second time on.
    fn movers(&mut self, n: usize) -> Vec<Process> {
        let now = Instant::now();
        if self.asked.replace(now).is_none_or(|t| now - t >= RECENT) {
            (self.moved, self.work) = (Some((moved(), now)), crate::services::work());
        }
        let row = |((exe, service), r): (&Who, &Rate)| Process { exe: exe.clone(), service: service.clone(), down: r.0, up: r.1, ..Default::default() };
        let mut out: Vec<_> = self.movers.iter().filter(|(_, r)| r.0 + r.1 >= 1024.0).map(row).collect();
        out.sort_by(|a, b| (b.down + b.up).total_cmp(&(a.down + a.up)).then_with(|| (&a.exe, &a.service).cmp(&(&b.exe, &b.service))));
        out.truncate(n);
        out
    }

    /// The hungriest programs, processes of one program added together.
    pub fn top(&mut self, n: usize, by: By) -> Vec<Process> {
        if by == By::Network {
            return self.movers(n);
        }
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
        let mut out: Vec<Process> = by_exe.into_iter().map(|(exe, (cpu, memory))| Process { exe, cpu, memory, ..Default::default() }).collect();
        if by == By::Memory {
            out.sort_by_key(|p| std::cmp::Reverse(p.memory));
        } else {
            out.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)));
        }
        out.truncate(n);
        out
    }
}

/// Everything that runs, and what it takes.
pub fn programs() -> Vec<Running> {
    let mut out = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            let pid = e.th32ProcessID;
            if pid > 4 {
                let memory = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok().and_then(|p| {
                    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
                    let done = GetProcessMemoryInfo(p, &mut c as *mut _ as _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32);
                    let _ = CloseHandle(p);
                    done.ok().map(|_| c.PrivateUsage as u64)
                });
                out.push(Running { file: crate::util::text(&e.szExeFile), path: program(pid).unwrap_or_default(), memory });
            }
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    out
}
/// The programs that run from this file.
pub fn running(exe: &str) -> Vec<u32> {
    let mut out = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            if e.th32ProcessID > 4 && program(e.th32ProcessID).is_some_and(|p| p.eq_ignore_ascii_case(exe)) {
                out.push(e.th32ProcessID);
            }
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    out
}
fn program(pid: u32) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let done = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(p);
        done.ok()?;
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}
fn process_cpu(old: Option<(u64, u64)>, created: u64, used: u64, dt: u64) -> f32 {
    match old {
        // Ignore a reused PID so a new process does not inherit an old one's CPU delta.
        Some((old_created, old_used)) if old_created == created && dt > 0 => used.saturating_sub(old_used) as f32 / dt as f32,
        _ => 0.0,
    }
}

/// Bytes per second, down and up.
type Rate = (f64, f64);
/// The file of a program, and which service it is.
type Who = (String, String);
/// Read longer ago than this is not read: it would be the average since then.
const RECENT: Duration = Duration::from_secs(10);
/// Who was connected this long ago may still be the one that has moved something.
const LINKED: Duration = Duration::from_secs(20);
/// As much in both directions at once is worth a look at whose it is.
const PASSING: f64 = 8192.0;
/// Between two readings that are closer together than this, a single packet looks like a flood.
const SHORT: Duration = Duration::from_millis(400);
/// What a process has moved over the network since it began.
#[derive(Clone, Debug, PartialEq, Default)]
struct Moved {
    exe: String,
    service: String,
    created: u64,
    down: u64,
    up: u64,
}
/// `None`: this Windows does not count it. It does since version 24H2, and tells everybody.
fn count(p: HANDLE) -> Option<(u64, u64)> {
    let mut c = [0u64; 2];
    let e = unsafe { NtQueryInformationProcess(p, PROCESSINFOCLASS(114), c.as_mut_ptr() as _, size_of_val(&c) as u32, std::ptr::null_mut()) };
    e.is_ok().then_some((c[0], c[1]))
}
/// Whether it can be told which program uses the network.
pub fn counts_network() -> bool {
    count(unsafe { GetCurrentProcess() }).is_some()
}
fn moved() -> HashMap<u32, Moved> {
    let mut all = HashMap::new();
    let mut ids = vec![0u32; 4096];
    let mut size = 0;
    let mut buf = [0u16; 1024];
    unsafe {
        if K32EnumProcesses(ids.as_mut_ptr(), size_of_val(&ids[..]) as u32, &mut size).as_bool() {
            for pid in ids.into_iter().take(size as usize / 4).filter(|p| *p > 4) {
                let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { continue };
                if let Some((down, up)) = count(p) {
                    let (mut a, mut b, mut k, mut u) = Default::default();
                    let _ = GetProcessTimes(p, &mut a, &mut b, &mut k, &mut u);
                    let mut len = buf.len() as u32;
                    if QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok() {
                        all.insert(pid, Moved { exe: String::from_utf16_lossy(&buf[..len as usize]), created: ft(a), down, up, ..Default::default() });
                    }
                }
                let _ = CloseHandle(p);
            }
        }
    }
    all
}
/// Who is connected, and whether that leads no further than this computer.
fn connections() -> Vec<(u32, bool)> {
    const ESTABLISHED: u32 = 5;
    /// The rows of a table: their number, and then one after the other.
    fn table<T: Copy>(family: u32) -> Vec<T> {
        let mut size = 0;
        // It may grow between asking for its size and reading it.
        for _ in 0..4 {
            let mut b = vec![0u32; size as usize / 4 + 1];
            let mut room = size_of_val(&b[..]) as u32;
            let e = unsafe { GetExtendedTcpTable(Some(b.as_mut_ptr() as _), &mut room, false, family, TCP_TABLE_OWNER_PID_CONNECTIONS, 0) };
            if e == 0 {
                let n = (b[0] as usize).min((size_of_val(&b[..]) - 4) / size_of::<T>());
                return (0..n).map(|i| unsafe { (b.as_ptr().add(1) as *const T).add(i).read_unaligned() }).collect();
            }
            size = room + 1024;
        }
        vec![]
    }
    let four = table::<MIB_TCPROW_OWNER_PID>(2).into_iter().filter(|r| r.dwState == ESTABLISHED);
    let six = table::<MIB_TCP6ROW_OWNER_PID>(23).into_iter().filter(|r| r.dwState == ESTABLISHED);
    let here = |ip: std::net::Ipv6Addr| ip.is_loopback() || ip.to_ipv4_mapped().is_some_and(|v| v.is_loopback());
    four.map(|r| (r.dwOwningPid, r.dwRemoteAddr == r.dwLocalAddr || r.dwRemoteAddr.to_ne_bytes()[0] == 127))
        .chain(six.map(|r| (r.dwOwningPid, r.ucRemoteAddr == r.ucLocalAddr || here(r.ucRemoteAddr.into()))))
        .collect()
}
/// Those that only talk to others on this computer. What they move is counted too, but never gets to the network.
fn at_home(all: &[(u32, bool)]) -> HashSet<u32> {
    let out: HashSet<u32> = all.iter().filter(|c| !c.1).map(|c| c.0).collect();
    all.iter().map(|c| c.0).filter(|p| !out.contains(p)).collect()
}
/// What each program has moved between two readings, and no more than there was in `all`: some of it may have stayed on this computer.
fn used(was: &HashMap<u32, Moved>, now: &HashMap<u32, Moved>, home: &HashSet<u32>, all: Rate, secs: f64) -> HashMap<Who, Rate> {
    let mut by: HashMap<Who, Rate> = HashMap::new();
    for (pid, m) in now.iter().filter(|(p, _)| !home.contains(p)) {
        // One that has just begun has moved all of it since.
        let old = was.get(pid).filter(|o| o.created == m.created).map_or((0, 0), |o| (o.down, o.up));
        let e = by.entry((m.exe.clone(), m.service.clone())).or_default();
        e.0 += m.down.saturating_sub(old.0) as f64 / secs.max(0.001);
        e.1 += m.up.saturating_sub(old.1) as f64 / secs.max(0.001);
    }
    by.values_mut().for_each(|r| *r = (r.0.min(all.0), r.1.min(all.1)));
    by
}
fn sum(by: &HashMap<Who, Rate>) -> Rate {
    by.values().fold((0.0, 0.0), |a, r| (a.0 + r.0, a.1 + r.1))
}
/// Without what comes in, goes out again just the same, and belongs to no program here.
fn without_passing(all: Rate, programs: Rate) -> Rate {
    let passing = (all.0 - programs.0).min(all.1 - programs.1).max(0.0);
    (all.0 - passing, all.1 - passing)
}
/// The programs and what is left of `all`, which is `rest`. `told` is what was said last: it changes gently, or the list would never stand still.
fn shares(mut by: HashMap<Who, Rate>, all: Rate, rest: String, told: &HashMap<Who, Rate>) -> HashMap<Who, Rate> {
    let sum = sum(&by);
    let left = ((all.0 - sum.0).max(0.0), (all.1 - sum.1).max(0.0));
    // Every packet has an envelope that no program knows about.
    if left.0 + left.1 > ((all.0 + all.1) * 0.15).max(4096.0) {
        by.insert((String::new(), rest), left);
    }
    for (who, old) in told {
        let e = by.entry(who.clone()).or_default();
        *e = (e.0 * 0.6 + old.0 * 0.4, e.1 * 0.6 + old.1 * 0.4);
    }
    by.retain(|_, r| r.0 + r.1 >= 1.0);
    by
}

/// Packets for this computer that an adapter has received, those that got as far as the part of Windows that reads addresses, and those that it
/// has passed on or thrown away because they were for somebody else.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Parcels {
    adapter: u32,
    read: u32,
    others: u32,
}
fn parcels(adapter: u32) -> Parcels {
    let mut p = Parcels { adapter, ..Default::default() };
    // IPv4 and IPv6.
    for family in [2, 23] {
        let mut s = MIB_IPSTATS_LH::default();
        if unsafe { GetIpStatisticsEx(&mut s, family) } == 0 {
            p.read = p.read.wrapping_add(s.dwInReceives);
            p.others = p.others.wrapping_add(s.dwInAddrErrors).wrapping_add(s.dwForwDatagrams);
        }
    }
    p
}
/// Which part of what has come in was for others, 0–1.
fn foreign(was: Parcels, now: Parcels) -> f64 {
    let (read, others) = (now.read.wrapping_sub(was.read), now.others.wrapping_sub(was.others));
    if was.adapter != now.adapter || read == 0 {
        return 0.0;
    }
    (others as f64 / read as f64).clamp(0.0, 1.0)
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
        // What others call out to everybody on the same network comes in here as well, and is nobody's download.
        let called = row.InMulticastOctets + row.InBroadcastOctets;
        Some((i, row.InOctets.saturating_sub(called), row.OutOctets))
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
    fn one_packet_is_no_flood() {
        let mut s = Sampler { rate: (7.0, 3.0), net: Some(((u32::MAX, 0, 0), Instant::now())), ..Default::default() };
        let soon = s.sample(false, false, false);
        assert_eq!((soon.down, soon.up), (7.0, 3.0), "asked again at once: what was said before");
        s.net = Some(((u32::MAX, 0, 0), Instant::now() - SHORT));
        let later = s.sample(false, false, false);
        assert_eq!((later.down, later.up), (0.0, 0.0), "another adapter");
    }
    #[test]
    fn who_uses_the_network() {
        let one = |exe: &str, created, down, up| Moved { exe: exe.into(), created, down, up, ..Default::default() };
        let who = |exe: &str| (exe.to_string(), String::new());
        let was = HashMap::from([(1, one("web", 1, 1000, 0)), (2, one("web", 1, 0, 0)), (3, one("server", 1, 0, 0)), (4, one("old", 1, 900_000, 0))]);
        let now = HashMap::from([(1, one("web", 1, 201_000, 0)), (2, one("web", 1, 100_000, 20_000)), (3, one("server", 1, 9_000_000, 0)), (4, one("new", 2, 10_000, 0))]);
        // The server only talks to this computer. The number 4 belongs to another program by now.
        let home = at_home(&[(3, true), (1, true), (1, false), (2, false)]);
        assert_eq!(home, HashSet::from([3]));
        let none = HashMap::new();
        let of = |all: Rate, told: &HashMap<Who, Rate>| shares(used(&was, &now, &home, all, 2.0), all, "Windows Update".into(), told);
        assert_eq!(of((160_000.0, 11_000.0), &none), HashMap::from([(who("web"), (150_000.0, 10_000.0)), (who("new"), (5000.0, 0.0))]));
        // A service downloads something: it does not say how much, but who else.
        assert_eq!(of((900_000.0, 10_000.0), &none)[&(String::new(), "Windows Update".into())], (745_000.0, 0.0));
        // Nothing gets to the network, whatever they tell each other.
        assert!(of((0.0, 0.0), &none).is_empty());
        // It fades instead of blinking.
        let r = shares(HashMap::new(), (0.0, 0.0), String::new(), &HashMap::from([(who("web"), (1000.0, 0.0))]));
        assert_eq!(r, HashMap::from([(who("web"), (400.0, 0.0))]));
    }
    /// To look at while something is going on: `cargo test -p smooth-platform --lib who_is_it -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn who_is_it() {
        let mut s = Sampler::default();
        for _ in 0..12 {
            let t = Instant::now();
            let x = s.sample(false, false, false);
            let top = s.top(6, By::Network);
            println!("{:.0} {:.0} in {:?}", x.down, x.up, t.elapsed());
            top.iter().for_each(|p| println!("    {:>9.0} {:>9.0} {} [{}]", p.down, p.up, p.exe.rsplit('\\').next().unwrap(), p.service));
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    #[test]
    fn what_passes_through_is_not_ours() {
        // A gateway for others: 5 MB come in and go out again, and this computer itself reads something.
        assert_eq!(without_passing((5_300_000.0, 5_020_000.0), (300_000.0, 20_000.0)), (300_000.0, 20_000.0));
        assert_eq!(without_passing((5_000_000.0, 5_000_000.0), (0.0, 0.0)), (0.0, 0.0));
        // Some of them have a limit, so not everything goes on. A service downloads: that is ours.
        assert_eq!(without_passing((900_000.0, 30_000.0), (50_000.0, 20_000.0)), (890_000.0, 20_000.0));
        // A call, and a large upload: all of it belongs to somebody here.
        for all in [(400_000.0, 390_000.0), (20_000.0, 9_000_000.0)] {
            assert_eq!(without_passing(all, all), all);
        }
        // Programs may say more than there was.
        assert_eq!(without_passing((100.0, 50.0), (200.0, 10.0)), (100.0, 50.0));
        // What Windows itself passes on, or throws away.
        let p = |adapter, read, others| Parcels { adapter, read, others };
        assert_eq!((foreign(p(1, 100, 10), p(1, 1100, 910)), foreign(p(1, 100, 10), p(1, 1100, 10))), (0.9, 0.0));
        assert_eq!((foreign(p(1, 100, 0), p(2, 1100, 900)), foreign(p(1, 5, 5), p(1, 5, 5)), foreign(p(1, u32::MAX, 0), p(1, 9, 5))), (0.0, 0.0, 0.5));
        // Without anybody to ask it is told right away. A bit of a download belongs to it all the same.
        let mut s = Sampler::default();
        assert_eq!(s.own((1_000_000.0, 950_000.0), 0.9, Instant::now()).1, 50_000.0 - if counts_network() { 50_000.0 } else { 0.0 });
        assert_eq!(s.own((1_000_000.0, 5_000.0), 0.0, Instant::now()), (1_000_000.0, 5_000.0));
    }
    #[test]
    fn windows_counts_what_a_program_moves() {
        use std::io::{Read, Write};
        if !counts_network() {
            return;
        }
        let me = std::process::id();
        let before = moved()[&me].clone();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut a = std::net::TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let mut b = l.accept().unwrap().0;
        for _ in 0..20 {
            a.write_all(&[7; 10_000]).unwrap();
            b.read_exact(&mut [0; 10_000]).unwrap();
        }
        let after = moved()[&me].clone();
        assert!(after.down - before.down >= 200_000 && after.up - before.up >= 200_000, "{before:?} {after:?}");
        assert!(connections().contains(&(me, true)), "and that it stays here");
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
    fn all_of_a_program_can_be_ended_and_nothing_else() {
        // A copy under another path, so that no program of the user is meant.
        let dir = std::env::temp_dir().join(format!("smooth-end-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (one, other) = (dir.join("one.exe"), dir.join("other.exe"));
        let start = |p: &std::path::Path| {
            std::fs::copy(r"C:\Windows\System32\PING.EXE", p).unwrap();
            let go = || std::process::Command::new(p).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
            [go(), go()]
        };
        let (mut a, mut b) = (start(&one), start(&other));
        let mut found = running(&one.to_string_lossy().to_uppercase());
        found.sort();
        let mut ids = a.each_ref().map(|c| c.id());
        ids.sort();
        assert_eq!(found, ids);
        assert!(found.into_iter().all(crate::wins::end_task));
        a.iter_mut().for_each(|c| assert!(!c.wait().unwrap().success()));
        assert_eq!((running(&one.to_string_lossy()).len(), running(&other.to_string_lossy()).len()), (0, 2));
        b.iter_mut().for_each(|c| drop((c.kill(), c.wait())));
        let _ = std::fs::remove_dir_all(dir);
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
