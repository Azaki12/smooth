//! The values behind the switches against what Windows does for its maker, and the apps of Windows that can be removed.
//!
//! What can be written is the list in `smooth_core::debloat`. Nothing here takes a path or the name of a value from anybody.
use crate::util::{reg_drop, reg_holds, reg_set_u32, reg_text, reg_typed, reg_u32};
use crate::{apps, helper, stats, util};
use smooth_core::debloat::{self as core, Change, Edition, Extra, Hive, Id, Kept, No, Places, Store, Value, Windows};
use smooth_core::removal::Remove;
use smooth_core::startup::Now;
use std::result::Result;
use windows::core::HSTRING;
use windows::Management::Deployment::PackageManager;
use windows::Win32::System::Registry::*;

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
    /// What others have written while the last question was open.
    meanwhile: Vec<(Id, Kept)>,
}
impl Default for Registry {
    fn default() -> Registry {
        Registry { user: (HKEY_CURRENT_USER, String::new()), machine: (HKEY_LOCAL_MACHINE, String::new()), meanwhile: vec![] }
    }
}
impl Registry {
    fn at(&self, id: Id) -> (HKEY, String, &'static str) {
        let (hive, key, name) = id.place();
        let (root, before) = if hive == Hive::User { &self.user } else { &self.machine };
        (*root, format!("{before}{key}"), name)
    }
    /// Whether nothing is left in the key of a value once all these changes are made.
    fn empties(&self, c: &Change, all: &[Change]) -> bool {
        let (root, key, _) = self.at(c.id);
        let going = all.iter().filter(|o| o.to.is_none() && o.from.is_some() && o.id.place().1 == c.id.place().1).count();
        reg_holds(root, &key) == Ok(Some((0, going as u32)))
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
    fn bare(&self, id: Id) -> bool {
        let (root, key, _) = self.at(id);
        reg_holds(root, &key) == Ok(None)
    }
    fn clear(&mut self, id: Id) {
        let (root, key, _) = self.at(id);
        util::reg_clear(root, &key);
    }
}
impl Store for Registry {
    /// Windows asks the person, and a program of Windows does it.
    fn ask(&mut self, all: &[Change]) -> Vec<Result<(), No>> {
        let who = util::user_sid().unwrap_or_default();
        // `reg.exe` looks at the key again just before it takes it out. This is so that nothing depends on that alone.
        let job = |c: &Change| core::job(&Change { clear: c.clear && self.empties(c, all), ..*c }, &who);
        let from: Vec<Kept> = all.iter().map(|c| Kept::Is(c.from)).collect();
        let (said, others) = helper::ask(&all.iter().map(job).collect::<Vec<_>>(), &from, |i| self.get(all[i].id).ok());
        self.meanwhile = others.into_iter().map(|(i, k)| (all[i].id, k)).collect();
        said
    }
    fn meanwhile(&self) -> Vec<(Id, Kept)> {
        self.meanwhile.clone()
    }
}

/// The full names of a package for this user, and its folder.
fn packages(e: Extra) -> windows::core::Result<Vec<(String, String)>> {
    let all = PackageManager::new()?.FindPackagesByUserSecurityIdPackageFamilyName(&HSTRING::new(), &HSTRING::from(e.family()))?;
    let folder = |p: &windows::ApplicationModel::Package| p.InstalledLocation().and_then(|l| l.Path()).map(|p| p.to_string()).unwrap_or_default();
    Ok(all.into_iter().filter_map(|p| Some((p.Id().ok()?.FullName().ok()?.to_string(), folder(&p)))).collect())
}
/// Which of the apps this user has, and what they take now.
pub fn extras() -> Vec<(Extra, Now)> {
    let there: Vec<(Extra, Vec<(String, String)>)> = Extra::ALL.into_iter().filter_map(|e| Some((e, packages(e).ok().filter(|p| !p.is_empty())?))).collect();
    if there.is_empty() {
        return vec![];
    }
    let running = stats::programs();
    there.into_iter().map(|(e, p)| (e, core::takes(&p.iter().map(|p| p.1.as_str()).collect::<Vec<_>>(), &running))).collect()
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
            Own(Registry { user: (HKEY_CURRENT_USER, format!(r"{at}\user\")), machine: (HKEY_CURRENT_USER, format!(r"{at}\machine\")), meanwhile: vec![] }, at)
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
    fn a_key_goes_only_while_it_is_empty() {
        let mut o = Own::new("clear");
        let ids = [Id::EdgeBoost, Id::EdgeBackground];
        assert!(o.0.bare(ids[0]));
        // Nothing there is no mistake.
        o.0.clear(ids[0]);
        ids.iter().for_each(|i| o.0.write(*i, Some(0)).unwrap());
        assert!(!o.0.bare(ids[0]));
        let off = ids.map(|id| Change { id, from: Some(0), to: None, clear: true });
        assert!(o.0.empties(&off[0], &off) && !o.0.empties(&off[0], &off[..1]));
        o.0.write(ids[0], None).unwrap();
        o.0.clear(ids[0]);
        assert!(!o.0.bare(ids[0]) && o.0.get(ids[1]) == Ok(Kept::Is(Some(0))));
        // With a key of somebody else in it, it stays.
        let (root, key, _) = o.0.at(ids[0]);
        util::reg_set_u32(root, &format!(r"{key}\Recommended"), "x", 1).unwrap();
        o.0.write(ids[1], None).unwrap();
        o.0.clear(ids[0]);
        assert!(!o.0.bare(ids[0]) && !o.0.empties(&off[1], &off));
        util::reg_delete_tree(root, &format!(r"{key}\Recommended"));
        o.0.clear(ids[0]);
        assert!(o.0.bare(ids[0]));
    }
    #[test]
    fn whoever_runs_this_is_known_to_the_registry() {
        let who = util::user_sid().unwrap();
        assert!(who.starts_with("S-1-") && !util::reg_keys(HKEY_USERS, &who).is_empty());
        // That is where the policies of the user are written.
        let c = Change { id: Id::Recall, from: None, to: Some(1), clear: false };
        assert!(core::job(&c, &who).is_some());
    }
    #[test]
    fn the_apps_can_be_listed() {
        assert!(extras().len() <= Extra::ALL.len());
    }
}
