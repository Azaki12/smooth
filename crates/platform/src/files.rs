//! Finding files through the index Windows already keeps, or through Everything while that runs. Nothing is indexed here.
use crate::everything;
use smooth_core::files::{self as core, Ask, How, Places};
pub use smooth_core::files::{Finder, Hit, Why};
use std::sync::Mutex;
use std::time::Instant;
use windows::core::*;
use windows::Storage::Search::*;
use windows::Storage::*;

/// When Everything was of no help the last time.
static FAILED: Mutex<Option<Instant>> = Mutex::new(None);

/// Files and folders whose name contains every word of `query`, the user's own first. `show` gets all there are whenever there are more, as long
/// as it is still the `current` question.
pub fn search(query: &str, with_everything: bool, current: impl Fn() -> bool, show: impl FnMut(Vec<Hit>)) {
    let words = core::words(query);
    let (Some(places), false) = (places(), words.is_empty()) else { return };
    let rests = core::rests(*FAILED.lock().unwrap(), Instant::now());
    let mut ask = Asks { words, places: places.clone(), current, show };
    if core::find(&mut ask, &places, query, with_everything && !rests).is_some() {
        *FAILED.lock().unwrap() = Some(Instant::now());
    }
}
/// Who would be asked now.
pub fn finder(with_everything: bool) -> Finder {
    let found = if with_everything { everything::state(everything::WINDOW) } else { None };
    match found {
        Some(Ok(version)) => {
            // It works again.
            *FAILED.lock().unwrap() = None;
            Finder::Everything(version)
        }
        Some(Err(why)) => Finder::Windows(Some(why)),
        None => Finder::Windows(None),
    }
}

fn places() -> Option<Places> {
    let of = |name: &str| std::env::var(name).ok().filter(|h| !h.is_empty());
    Some(Places::new(&of("USERPROFILE")?, &of("SystemRoot").unwrap_or_default(), crate::stats::fixed()))
}
struct Asks<C, S> {
    words: Vec<String>,
    places: Places,
    current: C,
    show: S,
}
impl<C: Fn() -> bool, S: FnMut(Vec<Hit>)> Ask for Asks<C, S> {
    fn everything(&mut self, own: bool) -> Option<std::result::Result<Vec<Hit>, Why>> {
        everything::find(everything::WINDOW, &self.places.question(&self.words, own))
    }
    fn windows(&mut self, own: bool, how: How, max: usize) -> Vec<Hit> {
        let names = names(&self.words, how);
        if own {
            return find(&self.places.home, &names, max).unwrap_or_default();
        }
        // A disk it does not index has nothing to say, and says so at once.
        let filter = format!("{names} AND NOT System.ItemPathDisplay:~<\"{}\\\"", self.places.home);
        let mut out = vec![];
        for disk in self.places.disks.iter().filter(|_| (self.current)()) {
            if out.len() < max {
                out.extend(find(&format!("{disk}:\\"), &filter, max - out.len()).unwrap_or_default());
            }
        }
        out
    }
    fn current(&self) -> bool {
        (self.current)()
    }
    fn show(&mut self, found: &[Hit]) {
        (self.show)(found.to_vec());
    }
}

/// The question to the index, about every word.
fn names(words: &[String], how: How) -> String {
    let is = match how {
        How::Starts => "$<",
        How::Anywhere => "~=",
    };
    words.iter().map(|w| format!("System.FileName:{is}\"{}\"", w.replace(['(', ')'], ""))).collect::<Vec<_>>().join(" AND ")
}
fn find(dir: &str, filter: &str, max: usize) -> Result<Vec<Hit>> {
    let o = QueryOptions::new()?;
    o.SetFolderDepth(FolderDepth::Deep)?;
    o.SetIndexerOption(IndexerOption::OnlyUseIndexer)?;
    o.SetUserSearchFilter(&HSTRING::from(filter))?;
    let sort = o.SortOrder()?;
    sort.Clear()?;
    sort.Append(&SortEntry { PropertyName: h!("System.DateModified").clone(), AscendingOrder: false })?;
    let dir = StorageFolder::GetFolderFromPathAsync(&HSTRING::from(dir))?.join()?;
    let items = dir.CreateItemQueryWithOptions(&o)?.GetItemsAsync(0, max as u32)?.join()?;
    Ok(items.into_iter().filter_map(|i| Some(Hit { name: i.Name().ok()?.to_string(), path: i.Path().ok()?.to_string(), folder: i.IsOfType(StorageItemTypes::Folder).unwrap_or(false) })).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_to_windows() {
        let w = core::words("harbour (plan)");
        assert_eq!(names(&w, How::Starts), r#"System.FileName:$<"harbour" AND System.FileName:$<"plan""#);
        assert_eq!(names(&w[..1], How::Anywhere), r#"System.FileName:~="harbour""#);
    }
}
