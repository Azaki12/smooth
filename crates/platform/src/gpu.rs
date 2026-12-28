//! How busy the graphics cards are, from the same counters Task Manager reads. They work for every make of card.
use std::collections::{HashMap, HashSet};
use windows::core::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Performance::*;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Gpu {
    /// Its busiest part, 0–1. A card has several: for 3D, for video, for copying.
    pub load: f32,
    pub used: u64,
    pub total: u64,
    pub name: String,
}

/// A card and what Windows says about its memory.
#[derive(Clone, Debug, Default, PartialEq)]
struct Card {
    /// The way it is written in the names of the counters.
    luid: String,
    name: String,
    own: u64,
    shared: u64,
}
/// Less than this is no memory of its own: the card is part of the processor and takes from that of the computer.
const OWN: u64 = 1 << 30;

pub struct Meter {
    query: PDH_HQUERY,
    engines: PDH_HCOUNTER,
    own: PDH_HCOUNTER,
    shared: PDH_HCOUNTER,
    cards: Vec<Card>,
    /// Every card the counters have named. A new driver gives all of them another number.
    met: HashSet<String>,
}
impl Drop for Meter {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

impl Meter {
    /// `None`: this Windows does not count what a graphics card does.
    pub fn new() -> Option<Meter> {
        unsafe {
            let mut m = Meter { query: Default::default(), engines: Default::default(), own: Default::default(), shared: Default::default(), cards: cards(), met: HashSet::new() };
            if PdhOpenQueryW(None, 0, &mut m.query) != 0 {
                return None;
            }
            for (path, c) in [
                (w!("\\GPU Engine(*)\\Utilization Percentage"), &mut m.engines),
                (w!("\\GPU Adapter Memory(*)\\Dedicated Usage"), &mut m.own),
                (w!("\\GPU Adapter Memory(*)\\Shared Usage"), &mut m.shared),
            ] {
                if PdhAddEnglishCounterW(m.query, path, 0, c) != 0 {
                    return None;
                }
            }
            // A load is what has happened between two looks.
            PdhCollectQueryData(m.query);
            Some(m)
        }
    }
    /// Every card, and what each process makes them do.
    pub fn sample(&mut self) -> (Vec<Gpu>, HashMap<u32, f32>) {
        unsafe {
            PdhCollectQueryData(self.query);
        }
        let (loads, by_process) = loads(&values(self.engines));
        if stranger(&mut self.met, loads.keys(), &self.cards) {
            self.cards = cards();
        }
        let (own, shared) = (values(self.own), values(self.shared));
        let sum = |all: &[(String, f64)], luid: &str| all.iter().filter(|(n, _)| n.contains(luid)).map(|v| v.1 as u64).sum::<u64>();
        let all = self.cards.iter().map(|c| {
            let load = loads.get(&c.luid).copied().unwrap_or(0.0);
            let own = sum(&own, &c.luid);
            let (used, total) = if c.own >= OWN { (own, c.own) } else { (own + sum(&shared, &c.luid), c.own + c.shared) };
            Gpu { load, used, total, name: c.name.clone() }
        });
        (all.collect(), by_process)
    }
}

/// Whether there is one among them that is not known and has not been seen before.
fn stranger<'a>(met: &mut HashSet<String>, all: impl Iterator<Item = &'a String>, cards: &[Card]) -> bool {
    all.filter(|l| met.insert((*l).clone()) && !cards.iter().any(|c| c.luid == **l)).count() > 0
}
/// `pid_4242_luid_0x00000000_0x0000C2B5_phys_0_eng_3_engtype_3D` → 4242, the card, the part of it.
fn engine(name: &str) -> Option<(u32, &str, &str)> {
    let rest = name.strip_prefix("pid_")?;
    let (pid, rest) = rest.split_once("_luid_")?;
    let (luid, rest) = rest.split_once("_phys_")?;
    Some((pid.parse().ok()?, luid, rest.split("_engtype_").next()?))
}
/// The busiest part of each card, and of each process. What all processes do on one part comes together there.
fn loads(all: &[(String, f64)]) -> (HashMap<String, f32>, HashMap<u32, f32>) {
    let (mut parts, mut own) = (HashMap::<(&str, &str), f64>::new(), HashMap::<(u32, &str, &str), f64>::new());
    for ((pid, luid, part), v) in all.iter().filter_map(|(n, v)| Some((engine(n)?, *v))) {
        *parts.entry((luid, part)).or_default() += v;
        *own.entry((pid, luid, part)).or_default() += v;
    }
    let most = |was: &mut f32, v: f64| *was = was.max((v / 100.0).clamp(0.0, 1.0) as f32);
    let (mut cards, mut processes) = (HashMap::new(), HashMap::new());
    parts.into_iter().for_each(|((luid, _), v)| most(cards.entry(luid.to_owned()).or_default(), v));
    own.into_iter().for_each(|((pid, ..), v)| most(processes.entry(pid).or_default(), v));
    (cards, processes)
}
fn values(c: PDH_HCOUNTER) -> Vec<(String, f64)> {
    unsafe {
        let (mut size, mut n) = (0u32, 0u32);
        if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, None) != PDH_MORE_DATA {
            return vec![];
        }
        // The names are behind the list, in the same piece of memory.
        let mut b = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); (size as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>())];
        if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, Some(b.as_mut_ptr())) != 0 {
            return vec![];
        }
        // 0 and 1: valid, and new.
        b.iter().take(n as usize).filter(|v| v.FmtValue.CStatus <= 1).map(|v| (v.szName.to_string().unwrap_or_default(), v.FmtValue.Anonymous.doubleValue)).collect()
    }
}
fn cards() -> Vec<Card> {
    let mut out = vec![];
    unsafe {
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return out };
        for i in 0.. {
            let Ok(d) = f.EnumAdapters1(i).and_then(|a| a.GetDesc1()) else { break };
            // Windows itself can stand in for a card.
            if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0 {
                out.push(Card {
                    luid: format!("0x{:08X}_0x{:08X}", d.AdapterLuid.HighPart, d.AdapterLuid.LowPart),
                    name: crate::util::text(&d.Description),
                    own: d.DedicatedVideoMemory as u64,
                    shared: d.SharedSystemMemory as u64,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_card_with_a_new_number_is_looked_up_once() {
        let (mut met, cards) = (HashSet::new(), [Card { luid: "one".into(), ..Default::default() }]);
        let mut look = |all: &[&str]| stranger(&mut met, all.iter().map(|a| a.to_string()).collect::<Vec<_>>().iter(), &cards);
        assert_eq!([look(&["one"]), look(&["one", "two"]), look(&["one", "two"]), look(&["three"]), look(&[])], [false, true, false, true, false]);
    }
    #[test]
    fn the_busiest_part_counts_as_in_task_manager() {
        let v = |n: &str, v: f64| (n.to_string(), v);
        let (cards, own) = loads(&[
            v("pid_10_luid_0x00000000_0x0000AAAA_phys_0_eng_0_engtype_3D", 30.0),
            v("pid_11_luid_0x00000000_0x0000AAAA_phys_0_eng_0_engtype_3D", 25.0),
            v("pid_10_luid_0x00000000_0x0000AAAA_phys_0_eng_4_engtype_VideoDecode", 40.0),
            v("pid_12_luid_0x00000000_0x0000BBBB_phys_0_eng_0_engtype_3D", 170.0),
            v("something else", 90.0),
        ]);
        assert_eq!((cards["0x00000000_0x0000AAAA"], cards["0x00000000_0x0000BBBB"], cards.len()), (0.55, 1.0, 2));
        assert_eq!((own[&10], own[&11], own.len()), (0.4, 0.25, 3));
    }
    #[test]
    fn this_computer_can_be_asked() {
        let Some(mut m) = Meter::new() else { return eprintln!("not counted here") };
        std::thread::sleep(std::time::Duration::from_millis(300));
        let t = std::time::Instant::now();
        let (cards, all) = m.sample();
        eprintln!("{cards:?}, {} processes, {:?}", all.len(), t.elapsed());
        assert!(cards.iter().all(|g| (0.0..=1.0).contains(&g.load) && g.total > 0 && !g.name.is_empty()) && all.values().all(|v| (0.0..=1.0).contains(v)));
    }
}
