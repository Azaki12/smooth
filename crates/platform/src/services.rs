//! Which service of Windows is at work, for programs that do not let anybody look into them. What a service moves over the network is not told
//! to those without rights, but who is connected is, and so is who has just used the processor.
use std::collections::{HashMap, HashSet};
use windows::core::*;
use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS};
use windows::Win32::System::Services::*;
use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;

/// The services in each process, by the names Windows shows for them.
pub fn running() -> HashMap<u32, Vec<String>> {
    let mut all: HashMap<u32, Vec<String>> = HashMap::new();
    unsafe {
        let Ok(m) = OpenSCManagerW(None, None, SC_MANAGER_ENUMERATE_SERVICE) else { return all };
        let mut room = vec![0u64; 32 * 1024];
        for _ in 0..3 {
            let bytes = std::slice::from_raw_parts_mut(room.as_mut_ptr() as *mut u8, room.len() * 8);
            let (mut more, mut n) = (0, 0);
            let done = EnumServicesStatusExW(m, SC_ENUM_PROCESS_INFO, SERVICE_WIN32, SERVICE_ACTIVE, Some(bytes), &mut more, &mut n, None, None);
            if done.is_ok() {
                for s in std::slice::from_raw_parts(room.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW, n as usize) {
                    all.entry(s.ServiceStatusProcess.dwProcessId).or_default().push(plain(&s.lpDisplayName.to_string().unwrap_or_default()).into());
                }
                break;
            }
            room = vec![0; room.len() + more as usize / 8 + 1024];
        }
        let _ = CloseServiceHandle(m);
    }
    all
}
/// One of a single user has the number of the session behind its name: `Clipboard User Service_5f2a1`.
fn plain(name: &str) -> &str {
    name.rsplit_once('_').filter(|(n, id)| !n.is_empty() && id.len() >= 4 && id.bytes().all(|b| b.is_ascii_hexdigit())).map_or(name, |x| x.0)
}

/// How much every process has worked since it began, and what its file is called.
pub fn work() -> HashMap<u32, (u64, String)> {
    const PROCESSES: SYSTEM_INFORMATION_CLASS = SYSTEM_INFORMATION_CLASS(5);
    let mut room = vec![0u64; 128 * 1024];
    let mut all = HashMap::new();
    unsafe {
        loop {
            if NtQuerySystemInformation(PROCESSES, room.as_mut_ptr() as _, room.len() as u32 * 8, std::ptr::null_mut()).is_ok() {
                break;
            }
            if room.len() > 8 << 20 {
                return all;
            }
            room = vec![0; room.len() * 2];
        }
        let mut at = room.as_ptr() as *const u8;
        loop {
            let p = &*(at as *const SYSTEM_PROCESS_INFORMATION);
            // In a place the documentation calls reserved: https://ntdoc.m417z.com/system_process_information
            let cycles = (at.add(0x18) as *const u64).read_unaligned();
            let name = if p.ImageName.Buffer.is_null() { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(p.ImageName.Buffer.0, p.ImageName.Length as usize / 2)) };
            all.insert(p.UniqueProcessId.0 as usize as u32, (cycles, name));
            if p.NextEntryOffset == 0 {
                return all;
            }
            at = at.add(p.NextEntryOffset as usize);
        }
    }
}

/// Who it was, of those that are connected and that nobody can look into: the one that has worked the most since `was`, and the next one if
/// it has not done much less.
pub fn busiest(was: &HashMap<u32, (u64, String)>, now: &HashMap<u32, (u64, String)>, connected: &HashSet<u32>, known: impl Fn(u32) -> bool, services: &HashMap<u32, Vec<String>>) -> String {
    let done = |p: &u32| Some(now.get(p)?.0.saturating_sub(was.get(p)?.0));
    let mut all: Vec<(u64, u32)> = connected.iter().filter(|p| !known(**p)).filter_map(|p| Some((done(p).filter(|d| *d > 0)?, *p))).collect();
    all.sort_by(|a, b| b.cmp(a));
    let most = all.first().map_or(0, |a| a.0);
    let mut names: Vec<String> = vec![];
    for (_, pid) in all.into_iter().filter(|a| a.0 > most / 3) {
        let name = match services.get(&pid) {
            Some(s) => s.iter().take(2).cloned().collect::<Vec<_>>().join(", "),
            None => now[&pid].1.trim_end_matches(".exe").into(),
        };
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names.truncate(2);
    names.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn services_have_names() {
        assert_eq!((plain("Clipboard User Service_5f2a1"), plain("Windows Update"), plain("My_Service")), ("Clipboard User Service", "Windows Update", "My_Service"));
        let (all, work) = (running(), work());
        assert!(all.len() > 10 && all.values().flatten().all(|n| !n.is_empty()), "{all:?}");
        let me = &work[&std::process::id()];
        assert!(me.0 > 0 && me.1.starts_with("smooth"), "{me:?}");
        assert!(all.keys().filter(|p| work.contains_key(p)).count() + 3 > all.len(), "they are the same numbers");
    }
    #[test]
    fn the_one_at_work_is_named() {
        let at = |n: [u64; 5]| [10, 20, 30, 40, 50].into_iter().zip(n).map(|(p, c)| (p, (c, format!("p{p}.exe")))).collect::<HashMap<u32, (u64, String)>>();
        let services = HashMap::from([(10, vec!["Windows Update".to_string()]), (20, vec!["Delivery".into()]), (30, vec!["Defender".into()])]);
        let who = |now, connected: &[u32]| busiest(&at([0; 5]), &at(now), &connected.iter().copied().collect(), |p| p == 50, &services);
        // The third one works hard and is not connected, and what the last one moves is known.
        assert_eq!(who([900, 10, 9000, 0, 9000], &[10, 20, 40, 50]), "Windows Update");
        assert_eq!(who([900, 800, 0, 700, 0], &[10, 20, 40]), "Windows Update, Delivery");
        assert_eq!(who([0, 0, 0, 5, 0], &[10, 40]), "p40");
        assert_eq!(who([0; 5], &[10, 20]), "");
    }
}
