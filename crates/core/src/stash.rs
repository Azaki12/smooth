//! What was copied, newest first: texts, files, pictures, codes from messages.
use crate::color::Color;
use crate::i18n::tr;
use crate::search::fold;
use serde::{Deserialize, Serialize, Serializer};
use std::time::{Duration, Instant};

/// The clipboard can report the same capture more than once. Use the stash's
/// content identity, never a global cooldown that would swallow different shots.
#[derive(Default)]
pub struct ShotOffers(Option<(u64, Instant)>);

impl ShotOffers {
    pub fn accept(&mut self, id: u64, now: Instant) -> bool {
        if self.0.is_some_and(|(last, at)| last == id && now.saturating_duration_since(at) < Duration::from_millis(1250)) {
            return false;
        }
        self.0 = Some((id, now));
        true
    }

    pub fn recent(&self, now: Instant) -> bool {
        self.0.is_some_and(|(_, at)| now.saturating_duration_since(at) < Duration::from_secs(5))
    }
}

/// The sum of the points of a picture in 16 hexadecimal digits: one that is kept here. Anything else is the path of a file.
pub fn own_picture(name: &str) -> bool {
    name.len() == 16 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum StashKind {
    Text(String),
    Files(Vec<String>),
    /// A PNG that is kept under this name, see `own_picture`.
    Image(String),
    Code {
        code: String,
        from: String,
    },
}

/// What is known about a picture besides its name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub bytes: u64,
    /// Taken of the screen, and not copied from somewhere.
    pub shot: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StashItem {
    pub id: u64,
    pub at: i64,
    pub pinned: bool,
    pub kind: StashKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<Picture>,
    /// What the user calls it. Such a text is a snippet, and stays for good.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Under which name its looks are kept, in 16 hexadecimal digits. Nothing: it is a plain text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub styled: String,
    /// How many bytes they take.
    #[serde(default, skip_serializing_if = "nothing")]
    pub looks: u64,
}
fn nothing(n: &u64) -> bool {
    *n == 0
}

/// What could not be kept of a copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    Looks,
    All,
}
/// Programs that copy all the time would say the same all the time, so each is said once in a day.
#[derive(Default)]
pub struct Told([Option<i64>; 2]);
impl Told {
    /// Whether it is time to say it. `now` in seconds.
    pub fn tell(&mut self, what: Lost, now: i64) -> bool {
        let last = &mut self.0[what as usize];
        let old = last.is_none_or(|at| now < at || now - at >= 24 * 3600);
        if old {
            *last = Some(now);
        }
        old
    }
}

/// A part of the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    All,
    Pictures,
    Texts,
    Files,
    Snippets,
}
impl Sort {
    pub const ALL: [Sort; 5] = [Sort::All, Sort::Pictures, Sort::Texts, Sort::Files, Sort::Snippets];
}

impl StashItem {
    /// The picture that stands for it: itself, or the first one among copied files.
    pub fn face(&self) -> Option<&str> {
        match &self.kind {
            StashKind::Image(p) => Some(p),
            StashKind::Files(f) => f.iter().find(|f| is_picture(f)).map(String::as_str),
            _ => None,
        }
    }
    pub fn snippet(&self) -> bool {
        !self.name.is_empty()
    }
    pub fn shot(&self) -> bool {
        self.picture.is_some_and(|p| p.shot)
    }
    /// The address, when the text is nothing else.
    pub fn link(&self) -> Option<&str> {
        let StashKind::Text(t) = &self.kind else { return None };
        let t = t.trim();
        ((t.starts_with("https://") || t.starts_with("http://")) && t.len() > 10 && !t.contains(char::is_whitespace)).then_some(t)
    }
    /// The colour, when the text is `#rrggbb` and nothing else.
    pub fn color(&self) -> Option<Color> {
        let StashKind::Text(t) = &self.kind else { return None };
        let t = t.trim();
        (t.len() == 7 && t.starts_with('#')).then(|| Color::parse(t)).flatten()
    }
    /// The beginning of a text in one line.
    pub fn line(&self) -> String {
        let t = match &self.kind {
            StashKind::Text(t) => t,
            StashKind::Code { code, .. } => code,
            _ => return String::new(),
        };
        // Someone may have copied a book.
        let head: String = t.trim_start().chars().take(400).collect();
        head.split_whitespace().collect::<Vec<_>>().join(" ")
    }
    pub fn is(&self, s: Sort) -> bool {
        match s {
            Sort::All => true,
            Sort::Pictures => self.face().is_some(),
            Sort::Texts => matches!(self.kind, StashKind::Text(_) | StashKind::Code { .. }),
            Sort::Files => matches!(self.kind, StashKind::Files(_)),
            Sort::Snippets => self.snippet(),
        }
    }
    /// What a search looks through.
    fn words(&self) -> String {
        const FAR: usize = 20_000;
        let mut t = match &self.kind {
            StashKind::Text(t) => t.chars().take(FAR).collect(),
            StashKind::Files(f) => f.iter().flat_map(|f| [f.as_str(), "\n"]).collect(),
            StashKind::Code { code, from } => format!("{code}\n{from}\ncode\n{}", tr("Code")),
            StashKind::Image(_) => String::new(),
        };
        if self.face().is_some() {
            t += &format!("\npicture\n{}", tr("Picture"));
        }
        if self.shot() {
            t += &format!("\nscreenshot\n{}", tr("Screenshot"));
        }
        if self.link().is_some() {
            t += "\nlink";
        }
        if self.snippet() {
            t += &format!("\n{}\nsnippet\n{}", self.name, tr("Snippet"));
        }
        t.chars().map(fold).collect()
    }
    fn weight(&self) -> u64 {
        match &self.kind {
            StashKind::Image(_) => self.picture.map_or(0, |p| p.bytes),
            StashKind::Text(t) => t.len() as u64,
            _ => 0,
        }
    }
    /// Something that is worthless in a few minutes, and nobody's business.
    fn passing(&self) -> bool {
        matches!(self.kind, StashKind::Code { .. }) && !self.pinned
    }
    pub fn is_image(&self) -> bool {
        matches!(self.kind, StashKind::Image(_))
    }
}

/// Is this file a picture, by its name?
pub fn is_picture(path: &str) -> bool {
    let end = path.rsplit(['\\', '/']).next().and_then(|n| n.rsplit_once('.')).map(|(_, e)| e.to_ascii_lowercase());
    matches!(end.as_deref(), Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "heic" | "avif" | "ico"))
}

/// Did a picture on the clipboard come from a program that takes screenshots? Windows does some of it
/// through helpers; for those `keys` counts, the seconds since the keys for a screenshot were pressed.
pub fn is_shot(program: &str, keys: Option<u64>) -> bool {
    let p = program.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
    let p = p.strip_suffix(".exe").unwrap_or(&p);
    const TAKERS: [&str; 16] = [
        "snippingtool",
        "screenclippinghost",
        "screensketch",
        "sharex",
        "greenshot",
        "lightshot",
        "flameshot",
        "picpick",
        "snagit",
        "snipaste",
        "pixpin",
        "ksnip",
        "gyazo",
        "monosnap",
        "fscapture",
        "winsnap",
    ];
    const HELPERS: [&str; 7] = ["", "explorer", "csrss", "svchost", "dllhost", "shellexperiencehost", "applicationframehost"];
    TAKERS.iter().any(|t| p.starts_with(t)) || HELPERS.contains(&p) && keys.is_some_and(|s| s <= 60)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Stash {
    #[serde(serialize_with = "lasting")]
    pub items: Vec<StashItem>,
    next: u64,
    /// Looks whose text is gone, until somebody takes their files away.
    #[serde(skip)]
    left: Vec<String>,
}

/// Login codes are never written down, unless somebody pinned one.
fn lasting<S: Serializer>(items: &[StashItem], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(items.iter().filter(|i| !i.passing()))
}

impl Stash {
    /// How many are kept, not counting pinned ones: pictures, and everything else.
    pub const PICTURES: usize = 60;
    pub const OTHERS: usize = 150;
    /// How much all of them may take.
    const PICTURE_BYTES: u64 = 400_000_000;
    const TEXT_BYTES: u64 = 6_000_000;
    const LOOK_BYTES: u64 = 200_000_000;

    /// The same thing copied again moves up. Returns the pictures and looks that fell out.
    pub fn push(&mut self, kind: StashKind, at: i64, picture: Option<Picture>) -> Vec<String> {
        let kind = self.code_in(&kind).unwrap_or(kind);
        let mut new = match self.items.iter().position(|x| x.kind == kind) {
            Some(i) => self.items.remove(i),
            None => {
                self.next += 1;
                StashItem { id: self.next, at, pinned: false, kind, picture: None, name: String::new(), styled: String::new(), looks: 0 }
            }
        };
        new.at = at;
        if let Some(p) = picture {
            new.picture = Some(Picture { shot: p.shot || new.shot(), ..p });
        }
        let image = new.is_image();
        self.items.insert(0, new);
        let gone = self.trim(image);
        self.gone(gone)
    }
    /// Somebody copied a text, with its looks or without. The same letters with other looks are something else once it was pinned or
    /// got a name: then it stays as it is. Gives back the number, and the looks that fell out.
    pub fn copy(&mut self, text: &str, styled: &str, looks: u64, at: i64) -> (u64, Vec<String>) {
        let mut new = StashItem { id: 0, at, pinned: false, kind: StashKind::Text(text.into()), picture: None, name: String::new(), styled: styled.into(), looks };
        if let Some(code) = self.code_in(&new.kind) {
            self.left.push(std::mem::take(&mut new.styled));
            (new.kind, new.looks) = (code, 0);
        }
        let same = self.items.iter().position(|x| x.kind == new.kind && x.styled == new.styled);
        match same.or_else(|| self.items.iter().position(|x| x.kind == new.kind && !x.pinned && !x.snippet())) {
            Some(i) => {
                let old = self.items.remove(i);
                self.left.push(old.styled);
                (new.id, new.pinned, new.name) = (old.id, old.pinned, old.name);
            }
            None => {
                self.next += 1;
                new.id = self.next;
            }
        }
        let id = new.id;
        self.items.insert(0, new);
        let gone = self.trim(false);
        (id, self.gone(gone))
    }
    /// Something in the list was used: it moves up.
    pub fn again(&mut self, id: u64, at: i64) {
        if let Some(n) = self.items.iter().position(|i| i.id == id) {
            self.items[n].at = at;
            self.items[..=n].rotate_right(1);
        }
    }
    /// Of those, and of what was left behind before, what nothing in the list needs any more.
    fn gone(&mut self, more: Vec<String>) -> Vec<String> {
        let mut all = std::mem::take(&mut self.left);
        all.extend(more);
        all.retain(|g| !g.is_empty() && !self.items.iter().any(|i| i.styled == *g || matches!(&i.kind, StashKind::Image(p) if p == g)));
        all.sort();
        all.dedup();
        all
    }
    /// Somebody copied a login code by hand, perhaps with the space it is written with. It is that code, and no text to keep.
    fn code_in(&self, kind: &StashKind) -> Option<StashKind> {
        let StashKind::Text(t) = kind else { return None };
        if t.len() > 40 {
            return None;
        }
        let t: String = t.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
        self.items.iter().map(|i| &i.kind).find(|k| matches!(k, StashKind::Code { code, .. } if *code == t)).cloned()
    }
    /// Let go of the oldest ones of a kind while there are too many. The newest always stays.
    /// If they are too heavy, it is the oldest heavy one that goes: a line of text makes no room.
    fn trim(&mut self, image: bool) -> Vec<String> {
        let (most, bytes) = if image { (Self::PICTURES, Self::PICTURE_BYTES) } else { (Self::OTHERS, Self::TEXT_BYTES) };
        let mut gone = vec![];
        loop {
            let of: Vec<usize> = (0..self.items.len()).filter(|&i| !self.items[i].pinned && self.items[i].is_image() == image).collect();
            let sum: u64 = of.iter().map(|&i| self.items[i].weight()).sum();
            if of.len() < 2 || of.len() <= most && sum <= bytes {
                break;
            }
            let heavy = of[1..].iter().rev().find(|&&i| self.items[i].weight() > bytes / most as u64);
            let last = heavy.filter(|_| of.len() <= most).unwrap_or(&of[of.len() - 1]);
            gone.push(self.items.remove(*last));
        }
        let mut gone = images(&gone);
        // Looks may be much heavier than their text, which stays when they go.
        let mut sum = 0;
        for i in self.items.iter_mut().filter(|i| !i.pinned && !i.styled.is_empty()) {
            if sum > 0 && sum + i.looks > Self::LOOK_BYTES {
                gone.push(std::mem::take(&mut i.styled));
                i.looks = 0;
            }
            sum += i.looks;
        }
        gone
    }
    /// What was kept could only be read now: what has been copied in the meantime is newer.
    pub fn after(&mut self, old: Stash) {
        for i in std::mem::replace(self, old).items.into_iter().rev() {
            let gone = match &i.kind {
                StashKind::Text(t) => {
                    // Nothing is known of its looks here, but perhaps there.
                    let same = self.items.iter().find(|o| i.styled.is_empty() && o.kind == i.kind && !o.pinned && !o.snippet()).map(|o| (o.styled.clone(), o.looks));
                    let (styled, looks) = same.unwrap_or((i.styled.clone(), i.looks));
                    self.copy(t, &styled, looks, i.at).1
                }
                _ => self.push(i.kind.clone(), i.at, i.picture),
            };
            self.left.extend(gone);
            self.items[0].pinned |= i.pinned;
            if i.snippet() {
                self.items[0].name = i.name;
            }
        }
    }
    /// When the last login code came that is not written down.
    pub fn last_code(&self) -> Option<i64> {
        self.items.iter().filter(|i| i.passing()).map(|i| i.at).max()
    }
    pub fn get(&self, id: u64) -> Option<&StashItem> {
        self.items.iter().find(|i| i.id == id)
    }
    /// Write a snippet down: over the text with that number, or as a new one. Gives back its number.
    pub fn write(&mut self, id: u64, name: &str, text: &str, at: i64) -> u64 {
        let kind = StashKind::Text(text.into());
        let old = self.items.iter().position(|i| i.id == id).or_else(|| self.items.iter().position(|i| i.kind == kind && !i.snippet()));
        let id = match old {
            Some(n) => self.items[n].id,
            None => {
                self.next += 1;
                self.items.insert(0, StashItem { id: self.next, at, pinned: true, kind: kind.clone(), picture: None, name: String::new(), styled: String::new(), looks: 0 });
                self.next
            }
        };
        // The same text without a name would only be there twice.
        let twin = |i: &StashItem| i.id != id && i.kind == kind && !i.snippet();
        self.left.extend(self.items.iter().filter(|i| twin(i)).map(|i| i.styled.clone()));
        self.items.retain(|i| !twin(i));
        if let Some(i) = self.items.iter_mut().find(|i| i.id == id) {
            (i.kind, i.name, i.pinned, i.at) = (kind, name.into(), true, at);
        }
        id
    }
    /// Say how a text looks. Gives back the looks nobody needs any more.
    pub fn dress(&mut self, id: u64, styled: &str, looks: u64) -> Vec<String> {
        let old = match self.items.iter_mut().find(|i| i.id == id) {
            Some(i) => {
                i.looks = looks;
                std::mem::replace(&mut i.styled, styled.into())
            }
            None => styled.into(),
        };
        self.gone(vec![old])
    }
    /// Everything that is kept beside the list and still in it.
    pub fn kept(&self) -> impl Iterator<Item = &str> {
        self.items.iter().flat_map(|i| [i.face(), Some(i.styled.as_str())]).flatten().filter(|p| own_picture(p))
    }
    /// Only the snippets stay, which nobody has copied but written.
    pub fn only_snippets(&mut self) {
        self.left.extend(self.items.iter().filter(|i| !i.snippet()).map(|i| i.styled.clone()));
        self.items.retain(StashItem::snippet);
    }
    pub fn remove(&mut self, id: u64) -> Vec<String> {
        let (gone, keep) = std::mem::take(&mut self.items).into_iter().partition(|i| i.id == id);
        self.items = keep;
        self.gone(images(&gone))
    }
    /// Older versions wrote login codes down. True if there were any.
    pub fn forget_codes(&mut self) -> bool {
        let n = self.items.len();
        self.items.retain(|i| !i.passing());
        self.items.len() < n
    }
    /// Pinned things survive.
    pub fn clear(&mut self) -> Vec<String> {
        let (keep, gone) = std::mem::take(&mut self.items).into_iter().partition(|i| i.pinned);
        self.items = keep;
        self.gone(images(&gone))
    }
    /// What fits a query, pinned ones first, then the newest. Every word has to be in there somewhere.
    pub fn find(&self, query: &str, sort: Sort) -> Vec<u64> {
        let words: Vec<String> = query.split_whitespace().map(|w| w.chars().map(fold).collect()).collect();
        let mut v: Vec<&StashItem> = self.items.iter().filter(|i| i.is(sort)).collect();
        if !words.is_empty() {
            v.retain(|i| {
                let t = i.words();
                words.iter().all(|w| t.contains(w.as_str()))
            });
        }
        // Whoever writes the name of a snippet means that one.
        let named = |i: &StashItem| {
            let name: String = i.name.chars().map(fold).collect();
            match words.first() {
                Some(w) if i.snippet() && name.starts_with(w.as_str()) => 0,
                Some(_) if i.snippet() && words.iter().all(|w| name.contains(w.as_str())) => 1,
                _ => 2,
            }
        };
        v.sort_by_key(|i| (!i.pinned, named(i)));
        v.iter().map(|i| i.id).collect()
    }
}

fn images(v: &[StashItem]) -> Vec<String> {
    v.iter()
        .filter_map(|i| match &i.kind {
            StashKind::Image(f) => Some(f.clone()),
            _ => Some(i.styled.clone()).filter(|s| !s.is_empty()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_flight_per_capture_not_one_per_clipboard_message() {
        let mut offers = ShotOffers::default();
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        assert!(!offers.recent(now));
        assert!(offers.accept(1, now));
        assert!(!offers.accept(1, at(140)));
        assert!(!offers.accept(1, at(600)));
        assert!(offers.accept(2, at(610)));
        assert!(!offers.accept(2, at(700)));
        assert!(offers.accept(2, at(1910)));
        assert!(offers.recent(at(1920)));
        assert!(!offers.recent(at(6910)));
    }

    fn text(t: &str) -> StashKind {
        StashKind::Text(t.into())
    }
    fn image(n: impl std::fmt::Display) -> StashKind {
        StashKind::Image(format!("{n}.png"))
    }
    const SHOT: Picture = Picture { w: 8, h: 6, bytes: 900, shot: true };

    #[test]
    fn moves_up_and_forgets() {
        let mut s = Stash::default();
        for i in 0..Stash::OTHERS {
            assert!(s.push(text(&format!("{i}")), 2, None).is_empty());
        }
        let id = s.items[5].id;
        let again = s.items[5].kind.clone();
        s.push(again, 3, None);
        assert_eq!((s.items.len(), s.items[0].id, s.items[0].at), (Stash::OTHERS, id, 3), "the same thing, higher up");
        s.push(text("one more"), 4, None);
        assert_eq!((s.items.len(), s.items.iter().any(|i| i.kind == text("0"))), (Stash::OTHERS, false));
        s.items[0].pinned = true;
        s.clear();
        assert_eq!(s.items.len(), 1);
    }
    const A: &str = "00000000000000aa";
    const B: &str = "00000000000000bb";
    const C: &str = "00000000000000cc";
    #[test]
    fn other_looks_are_something_else_once_it_is_pinned() {
        let list = |s: &Stash| s.items.iter().map(|i| (i.styled.clone(), i.snippet(), i.pinned)).collect::<Vec<_>>();
        let of = |s: &str, n: bool, p: bool| (s.to_string(), n, p);
        let mut s = Stash::default();
        let snip = s.write(0, "sig", "Nora Lind", 1);
        s.dress(snip, A, 5);
        // The new signature has the same words, and then somebody copies them without looks.
        assert_eq!(s.copy("Nora Lind", B, 5, 2).1, Vec::<String>::new());
        assert_eq!(list(&s), [of(B, false, false), of(A, true, true)]);
        let (id, gone) = s.copy("Nora Lind", "", 0, 3);
        assert_eq!((gone, list(&s)), (vec![B.to_string()], vec![of("", false, false), of(A, true, true)]), "the last copy counts");
        s.items[0].pinned = true;
        assert_ne!(s.copy("Nora Lind", B, 5, 4).0, id);
        // What is there just like that moves up, whatever it is called.
        assert_eq!(s.copy("Nora Lind", A, 5, 5), (snip, vec![]));
        assert_eq!(list(&s), [of(A, true, true), of(B, false, false), of("", false, true)]);
        s.again(id, 6);
        assert_eq!((s.items[0].id, s.items[0].at, s.items[1].id), (id, 6, snip));
        // A code has no looks.
        s.push(StashKind::Code { code: "123456".into(), from: "Bank".into() }, 7, None);
        let (_, gone) = s.copy("123 456", C, 5, 8);
        assert_eq!((gone, s.items[0].styled.as_str(), s.items.len()), (vec![C.to_string()], "", 4));
    }
    #[test]
    fn looks_that_nobody_needs_give_their_file_back() {
        let mut s = Stash::default();
        s.copy("Kind regards", A, 5, 1);
        let snip = s.write(0, "sig", "Regards", 2);
        s.dress(snip, B, 5);
        // It is changed so that it says the same as something in the list.
        s.write(snip, "sig", "Kind regards", 3);
        assert_eq!((s.dress(snip, C, 5), s.items.len()), (vec![A.to_string(), B.into()], 1));
        // Two that look alike share them.
        s.copy("Kind regards", C, 5, 4);
        let id = s.copy("Hello", C, 5, 5).0;
        assert_eq!((s.remove(id), s.remove(snip)), (vec![], vec![C.to_string()]));
        // What was copied before the list could be read.
        let (mut old, mut new) = (Stash::default(), Stash::default());
        old.copy("a", A, 5, 1);
        new.copy("a", B, 5, 2);
        new.after(old);
        assert_eq!((new.items.len(), new.items[0].styled.as_str()), (1, B));
        assert_eq!(new.clear(), [A, B]);
    }
    #[test]
    fn looks_take_no_more_than_their_room() {
        let mut s = Stash::default();
        let keep = s.copy("pinned", A, 90_000_000, 0).0;
        s.items[0].pinned = true;
        let mut gone = vec![];
        for i in 1..50 {
            gone.extend(s.copy(&format!("mail {i}"), &format!("{i:016x}"), 7_000_000, i).1);
        }
        assert_eq!((s.items.len(), gone.len()), (50, 49 - 28), "the texts stay");
        assert!(s.items.iter().map(|i| i.looks).sum::<u64>() <= Stash::LOOK_BYTES + 90_000_000);
        assert!(s.get(keep).unwrap().styled == A && s.items[0].styled == format!("{:016x}", 49) && gone.contains(&format!("{:016x}", 1)));
        let back: Stash = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.items, s.items);
    }
    #[test]
    fn the_same_is_told_once_in_a_day() {
        let mut t = Told::default();
        assert_eq!(
            [(Lost::Looks, 100), (Lost::Looks, 101), (Lost::All, 102), (Lost::All, 103), (Lost::Looks, 100 + 86_400), (Lost::Looks, 50)].map(|(l, at)| t.tell(l, at)),
            [true, false, true, false, true, true]
        );
    }
    #[test]
    fn texts_do_not_push_pictures_out() {
        let mut s = Stash::default();
        s.push(image("a"), 1, Some(SHOT));
        for i in 0..Stash::OTHERS + 5 {
            assert!(s.push(text(&format!("{i}")), 2, None).is_empty());
        }
        let gone: Vec<_> = (0..Stash::PICTURES).flat_map(|i| s.push(image(i), 3, Some(SHOT))).collect();
        assert_eq!(gone, ["a.png"]);
    }
    #[test]
    fn big_pictures_make_room() {
        let big = Some(Picture { bytes: Stash::PICTURE_BYTES / 2, ..SHOT });
        let mut s = Stash::default();
        assert!(s.push(image(1), 1, big).is_empty() && s.push(image(2), 2, big).is_empty());
        s.items[1].pinned = true;
        assert!(s.push(image(3), 3, big).is_empty(), "what is pinned does not count");
        assert_eq!(s.push(image(4), 4, big), ["2.png"]);
        assert_eq!(s.push(image(5), 5, Some(Picture { bytes: Stash::PICTURE_BYTES * 2, ..SHOT })), ["3.png", "4.png"], "the newest stays, whatever it weighs");
    }
    #[test]
    fn a_picture_stays_a_screenshot() {
        let mut s = Stash::default();
        s.push(image(1), 1, Some(SHOT));
        s.push(image(1), 2, Some(Picture { shot: false, ..SHOT }));
        s.push(image(1), 3, None);
        assert_eq!((s.items.len(), s.items[0].picture), (1, Some(SHOT)));
    }
    #[test]
    fn finds() {
        let mut s = Stash::default();
        s.push(text("Zażółć gęślą jaźń"), 1, None);
        s.push(image(1), 2, Some(SHOT));
        s.push(image(2), 3, Some(Picture { shot: false, ..SHOT }));
        s.push(StashKind::Files(vec![r"C:\Trip\Beach.JPG".into(), r"C:\Trip\plan.pdf".into()]), 4, None);
        s.push(text("https://example.com/plan"), 5, None);
        s.items[4].pinned = true;
        let all: Vec<u64> = s.find("", Sort::All);
        assert_eq!(all, [1, 5, 4, 3, 2], "pinned first, then the newest");
        assert_eq!(s.find("gesla ZAZ", Sort::All), [1]);
        assert_eq!(s.find("screenshot", Sort::All), [2]);
        assert_eq!(s.find("picture", Sort::All), [4, 3, 2]);
        assert_eq!(s.find("plan", Sort::All), [5, 4]);
        assert_eq!(s.find("plan", Sort::Files), [4]);
        assert_eq!(s.find("", Sort::Pictures), [4, 3, 2]);
        assert_eq!(s.find("", Sort::Texts), [1, 5]);
        assert!(s.find("plan nothing", Sort::All).is_empty());
    }
    #[test]
    fn looks_go_with_their_text_and_not_before() {
        let mut s = Stash::default();
        s.push(text("a"), 1, None);
        let id = s.items[0].id;
        assert!(s.dress(id, "00000000000000aa", 0).is_empty());
        // Copied again it is the same text, and used here it keeps them.
        s.push(text("a"), 2, None);
        assert_eq!(s.items[0].styled, "00000000000000aa");
        let own = s.write(0, "mine", "b", 3);
        assert!(s.dress(own, "00000000000000aa", 0).is_empty() && s.kept().count() == 2);
        assert!(s.dress(id, "00000000000000bb", 0).is_empty(), "the other one still has them");
        assert_eq!(s.dress(own, "", 0), ["00000000000000aa"]);
        assert_eq!(s.dress(99, "00000000000000cc", 0), ["00000000000000cc"], "it is gone by now");
        let old: Stash = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        let mut new = Stash::default();
        new.push(text("a"), 5, None);
        new.after(old);
        assert_eq!(new.items.iter().find(|i| i.kind == text("a")).unwrap().styled, "00000000000000bb");
        assert_eq!(s.remove(id), ["00000000000000bb"]);
    }
    #[test]
    fn snippets_have_a_name_and_stay() {
        let mut s = Stash::default();
        for t in ["my address is here", "Main Street 5", "b"] {
            s.push(text(t), 1, None);
        }
        let copied = s.items[1].id;
        assert_eq!(s.write(copied, "address", "Main Street 5\nCairo", 2), copied, "the copied text has a name now");
        let sig = s.write(0, "sig", "Kind regards", 3);
        let b = s.write(0, "Bee", "b", 4);
        assert_eq!(s.items.len(), 4, "the same text is there only once");
        assert_eq!(s.find("addr", Sort::All)[0], copied, "its name goes before a text with that word in it");
        assert_eq!(s.find("", Sort::Snippets).len(), 3);
        assert_eq!(s.find("cairo", Sort::Snippets), [copied], "or by what is in it");
        s.clear();
        s.push(text("Kind regards"), 9, None);
        assert_eq!((s.items.len(), s.items[0].id, s.items[0].name.as_str(), s.items[0].pinned), (3, sig, "sig", true), "copied once more it is still a snippet");
        let kept = serde_json::to_string(&s).unwrap();
        let mut again: Stash = serde_json::from_str(&kept).unwrap();
        assert_eq!(again.items, s.items);
        // Read late, with something new already there.
        let mut late = Stash::default();
        late.push(text("b"), 10, None);
        late.after(again.clone());
        assert_eq!(late.items[0].name, "Bee");
        again.push(text("x"), 11, None);
        again.only_snippets();
        assert_eq!((again.items.len(), again.write(b, "Bee", "bbb", 12), again.get(b).unwrap().line().as_str()), (3, b, "bbb"));
    }
    #[test]
    fn knows_what_it_is() {
        let of = |k| StashItem { id: 1, at: 0, pinned: false, kind: k, picture: None, name: String::new(), styled: String::new(), looks: 0 };
        assert_eq!(of(text(" https://a.example/x \n")).link(), Some("https://a.example/x"));
        assert_eq!(of(text("see https://a.example/x")).link(), None);
        assert!(of(text("#7aa2f7")).color().is_some() && of(text("#7aa2f")).color().is_none() && of(text("#general")).color().is_none());
        assert_eq!(of(text("  one\r\n\ttwo  ")).line(), "one two");
        assert_eq!(of(StashKind::Files(vec!["a.txt".into(), "b.png".into()])).face(), Some("b.png"));
        assert!(is_picture(r"C:\a.b\c.PnG") && !is_picture(r"C:\a.png\c") && !is_picture("png"));
    }
    #[test]
    fn screenshots() {
        for (program, keys, is) in [
            (r"C:\Program Files\WindowsApps\Microsoft.ScreenSketch\SnippingTool\SnippingTool.exe", None, true),
            ("ShareX.exe", None, true),
            (r"C:\Windows\explorer.exe", Some(3), true),
            ("", Some(60), true),
            ("", Some(61), false),
            ("", None, false),
            // Someone pressed the keys, gave up, and copied a picture from a page.
            ("msedge.exe", Some(5), false),
        ] {
            assert_eq!(is_shot(program, keys), is, "{program}");
        }
    }
    #[test]
    fn login_codes_are_not_written_down() {
        let code = |c: &str| StashKind::Code { code: c.into(), from: "Bank".into() };
        let mut s = Stash::default();
        s.push(text("a"), 1, None);
        s.push(code("111222"), 2, None);
        s.push(code("333444"), 3, None);
        s.items[0].pinned = true;
        let kept = serde_json::to_string(&s).unwrap();
        assert!(!kept.contains("111222") && kept.contains("333444") && s.items.len() == 3, "{kept}");
        assert_eq!(serde_json::from_str::<Stash>(&kept).unwrap().next, 3, "the next one gets a number of its own");
        assert!(s.last_code().is_some(), "those who only have what is written down are told when it came");
        assert!(s.forget_codes() && !s.forget_codes() && s.items.len() == 2 && s.last_code().is_none());
    }
    #[test]
    fn reads_what_older_versions_wrote() {
        let s: Stash = serde_json::from_str(r#"{"items":[{"id":7,"at":5,"pinned":true,"kind":{"Image":"x.png"}}],"next":7}"#).unwrap();
        assert_eq!((s.items[0].picture, s.items[0].pinned), (None, true));
        assert!(!serde_json::to_string(&s).unwrap().contains("picture"));
    }
    #[test]
    fn what_was_kept_comes_back_under_what_is_new() {
        let (mut old, mut s) = (Stash::default(), Stash::default());
        ["a", "b"].iter().for_each(|t| drop(old.push(text(t), 1, None)));
        old.items[0].pinned = true;
        ["c", "b", "d"].iter().for_each(|t| drop(s.push(text(t), 2, None)));
        s.after(old);
        let mut ids: Vec<_> = s.items.iter().map(|i| i.id).collect();
        assert_eq!(s.items.iter().map(|i| (i.line(), i.pinned)).collect::<Vec<_>>(), [("d".into(), false), ("b".into(), true), ("c".into(), false), ("a".into(), false)]);
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 4);
    }
    #[test]
    fn a_few_long_texts_do_not_wipe_the_rest() {
        let mut s = Stash::default();
        for i in 0..50 {
            s.push(StashKind::Files(vec![format!("{i}.txt")]), 1, None);
            s.push(text(&format!("short {i}")), 1, None);
        }
        for i in 0..12 {
            s.push(text(&format!("{i}{}", "x".repeat(199_000))), 2, None);
        }
        let light = s.items.iter().filter(|i| i.weight() < 1000).count();
        let sum: u64 = s.items.iter().map(StashItem::weight).sum();
        assert_eq!((light, sum <= Stash::TEXT_BYTES), (100, true));
        assert!(s.items[0].weight() > 1000, "the newest stays");
    }
    #[test]
    fn a_code_copied_by_hand_is_not_written_down() {
        for copied in ["482913", "482913 ", "482 913", "482-913"] {
            let mut s = Stash::default();
            s.push(StashKind::Code { code: "482913".into(), from: "Bank".into() }, 1, None);
            s.push(text(copied), 2, None);
            let kept = serde_json::to_string(&s).unwrap();
            assert!(!kept.contains(copied.trim()) && !kept.contains("482913"), "{kept}");
            assert_eq!((s.items.len(), s.items[0].at), (1, 2), "it is that code, higher up");
            s.push(text("4829131"), 3, None);
            assert_eq!(s.items.len(), 2, "another number is another number");
        }
    }
}
