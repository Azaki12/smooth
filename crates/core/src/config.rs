//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::buttons::Button;
use crate::cities::City;
use crate::color::Color;
use crate::date::Date;
use crate::feeds::Town;
use crate::layout::{self, Item, Placed, Room};
use crate::profiles::Profiles;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top, Left, Right });
choice!(
    /// Where along the bar an island stands: with the others in the middle, or at one of the ends. The start is on the left, or at the top.
    Stand { Middle, Start, End }
);
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// What is told about headsets, mice and the like: that they run low, also that they come and go, or nothing.
    Devices { Low, All, Off }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(
    /// What the island for the search looks like. At a side of the screen there is only room for the icon.
    SearchShows { Box, Icon }
);
choice!(
    /// Who gets the room that is left on the bar: both sides of the middle, which stays in the middle of the screen; the same, but both get
    /// as much; or everybody. `Free`: everything stays where it was put.
    Share { Middle, Balanced, Even, Free }
);
choice!(Glass { Live, Wallpaper, Solid });
choice!(Face { Digital, Analog });
choice!(
    /// The date below the time: none, `Tu 29`, or `Tuesday, December 29`.
    Day { Off, Short, Long }
);
choice!(Weight { Normal, Thin, Bold });
choice!(
    /// What the floating clock stands on.
    Ground { Glass, Solid, Off }
);
choice!(Corners { Rounded, Square, Round });

choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });
choice!(FindWith { Auto, Windows });

impl Edge {
    /// At a side of the screen the bar goes from the top to the bottom.
    pub fn upright(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
    /// Whether the way to the edge leads to larger numbers.
    pub fn far(self) -> bool {
        matches!(self, Edge::Bottom | Edge::Right)
    }
    /// Of a point, the part that goes along the bar.
    pub fn along(self, x: f32, y: f32) -> f32 {
        if self.upright() {
            y
        } else {
            x
        }
    }
    /// And how far it is from the edge, on a screen of that size.
    pub fn depth(self, (x, y): (f32, f32), (w, h): (f32, f32)) -> f32 {
        match self {
            Edge::Bottom => h - y,
            Edge::Top => y,
            Edge::Left => x,
            Edge::Right => w - x,
        }
    }
}
impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Gpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    Tray,
    ShowDesktop,
    Desktops,
    Profile,
    Search,
    /// Those somebody has made.
    Buttons,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::Pill,
        Island::Apps,
        Island::Search,
        Island::Buttons,
        Island::Memory,
        Island::Cpu,
        Island::Gpu,
        Island::Disk,
        Island::Network,
        Island::Ai,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
        Island::Tray,
        Island::Desktops,
        Island::Profile,
        Island::ShowDesktop,
    ];
    /// Which one can be done without rather than another, the higher the sooner.
    pub fn spare(self) -> usize {
        const BY: [Island; 14] = [
            Island::ShowDesktop,
            Island::Search,
            Island::Tray,
            Island::Buttons,
            Island::Desktops,
            Island::Profile,
            Island::Cpu,
            Island::Memory,
            Island::Ai,
            Island::Disk,
            Island::Network,
            Island::Gpu,
            Island::Wallpaper,
            Island::Github,
        ];
        BY.iter().position(|i| *i == self).unwrap_or(BY.len())
    }
    /// The pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
    pub profiles: Profiles,
    pub windows: Windows,
    pub clock: Floating,
    pub board: Board,
    /// The sticky notes, one more program of its kind.
    pub stickies: Stickies,
    /// The floating battery, one more.
    pub battery: Charge,
}
/// The list of what was copied that stays on the screen, like the clock a program of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
    pub show: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stickies {
    pub show: bool,
    /// Win+Shift+N begins a new one.
    pub key: bool,
    /// Tell in the morning what there is for the day, from that minute of the day on.
    pub morning: bool,
    pub at: u16,
}
impl Default for Stickies {
    fn default() -> Self {
        Self { show: false, key: true, morning: true, at: 8 * 60 }
    }
}
/// The battery that floats, for computers that have one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Charge {
    pub show: bool,
    /// How long it lasts, or that it is being charged.
    pub time: bool,
    /// Also above films and games.
    pub over: bool,
    /// Clicks go to what is under it.
    pub through: bool,
}
impl Default for Charge {
    fn default() -> Self {
        Self { show: false, time: true, over: true, through: false }
    }
}
/// The clock that floats on the desktop, a program of its own that comes and goes with the bar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Floating {
    pub show: bool,
    pub face: Face,
    pub hours: Clock,
    pub seconds: bool,
    pub day: Day,
    /// On the dial.
    pub numbers: bool,
    /// How large, 1 being the size it comes with.
    pub size: f32,
    /// Name of a typeface. Empty: the one of everything else.
    pub font: String,
    pub weight: Weight,
    /// `#rrggbb`, `accent`, or empty: whatever can be read there.
    pub color: String,
    pub ground: Ground,
    /// `#rrggbb`, `accent`, or empty: the colour of the glass.
    pub back: String,
    pub corners: Corners,
    pub opacity: f32,
    /// Above other windows. Otherwise it lies on the desktop, below all of them.
    pub above: bool,
    /// Clicks go to what is under it.
    pub through: bool,
    /// What time it is elsewhere, under the time.
    pub cities: Vec<City>,
    /// How long it takes until then, below them.
    pub days: Vec<Ahead>,
}
/// A day to count down to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ahead {
    pub name: String,
    pub on: Date,
}
impl Default for Floating {
    fn default() -> Self {
        Self {
            show: false,
            face: Face::Digital,
            hours: Clock::Auto,
            seconds: false,
            day: Day::Long,
            numbers: true,
            size: 1.0,
            font: String::new(),
            weight: Weight::Normal,
            color: String::new(),
            ground: Ground::Glass,
            back: String::new(),
            corners: Corners::Rounded,
            opacity: 1.0,
            above: true,
            through: false,
            cities: vec![],
            days: vec![],
        }
    }
}
impl Floating {
    pub const SIZE_MIN: f32 = 0.5;
    pub const SIZE_MAX: f32 = 4.0;
    pub const OPACITY_MIN: f32 = 0.2;
    fn repair(&mut self) {
        let within = |v: f32, lo: f32, hi: f32| if v.is_finite() { (v.clamp(lo, hi) * 100.0).round() / 100.0 } else { 1.0 };
        self.size = within(self.size, Self::SIZE_MIN, Self::SIZE_MAX);
        self.opacity = within(self.opacity, Self::OPACITY_MIN, 1.0);
        self.cities.truncate(crate::cities::MOST);
        self.days.truncate(crate::cities::MOST);
        for c in [&mut self.color, &mut self.back] {
            if c != "accent" && Color::parse(c).is_none() {
                c.clear();
            }
        }
    }
}

/// Which windows were where.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Windows {
    pub layouts: Vec<crate::layouts::Layout>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// `auto`, or the code of one of the languages in `i18n`.
    pub language: String,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
}

/// Apps that share a place on the bar.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folder {
    pub id: u32,
    pub name: String,
    pub apps: Vec<String>,
    /// Two apps that open side by side with one click.
    pub pair: bool,
}
const FOLDER: &str = "folder:";
impl Folder {
    /// What it goes by among the apps.
    pub fn key(&self) -> String {
        format!("{FOLDER}{}", self.id)
    }
    pub fn is(key: &str) -> bool {
        key.starts_with(FOLDER)
    }
    /// A third one makes an ordinary folder of it.
    pub fn is_pair(&self) -> bool {
        self.pair && self.apps.len() == 2
    }
}

/// A bar somebody has arranged, as it was then.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seen {
    pub length: f32,
    pub margin: f32,
    /// How long everybody was. Who is not in it was not to be seen.
    pub widths: BTreeMap<Island, f32>,
    /// Who has been hidden since: where it began, and how long it was.
    pub away: BTreeMap<Island, (f32, f32)>,
    /// Every row is arranged by itself. In versions before 0.15 who stood over others was always in the middle of them.
    pub rows: bool,
    /// Who stands over others.
    pub aloft: BTreeMap<Island, Aloft>,
}
/// Where an island stands that is not in the row at the edge of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Aloft {
    /// Counted from the edge of the screen, where 0 is.
    pub row: usize,
    /// How far its middle is from that of another one, which is in the row at the edge. So it goes with that one on another screen.
    pub over: Island,
    pub by: f32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub order: Vec<Island>,
    /// Who does not stand in the middle.
    pub places: BTreeMap<Island, Stand>,
    /// Who shares a place with others, one over the other: each group from the edge of the screen on.
    pub stacks: Vec<Vec<Island>>,
    /// Where somebody has put them, as `layout::rest` counts it. Who is not in it stands right behind the one before.
    pub spots: BTreeMap<Island, f32>,
    /// How it looked when they did, on a bar that lies and on one that stands.
    pub lying: Seen,
    pub standing: Seen,
    /// How long somebody wants them, on a bar that lies and on one that stands. The others are as long as what is on them.
    pub widths: BTreeMap<Island, f32>,
    pub heights: BTreeMap<Island, f32>,
    /// How much space there is between two islands, and who gets what is left over.
    pub gap: f32,
    pub share: Share,
    pub search: SearchShows,
    pub all_screens: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Open panels beside the bar without moving its islands.
    pub floating_panels: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    pub middle_click_closes: bool,
    pub labels: bool,
    pub disk: DiskShows,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
    /// What is in them is pinned, and they stand where the first of their apps stands.
    pub folders: Vec<Folder>,
    pub buttons: Vec<Button>,
}

impl Bar {
    pub fn repair(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.order.retain(|i| seen.insert(*i));
        for (must, at) in [(Island::Pill, self.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.order.contains(&must) {
                self.order.insert(at.min(self.order.len()), must);
            }
        }
        let mut seen = std::collections::HashSet::new();
        for s in &mut self.stacks {
            s.retain(|i| seen.insert(*i));
            s.truncate(Bar::ROWS);
        }
        self.stacks.retain(|s| s.len() > 1);
        self.close_ranks();
        self.spots.retain(|_, at| at.is_finite());
        self.spots.values_mut().for_each(|at| *at = at.clamp(0.0, 1.0));
        for s in [&mut self.lying, &mut self.standing] {
            let good = |v: f32| (0.0..1e5).contains(&v);
            s.widths.retain(|_, w| good(*w));
            s.away.retain(|_, a| good(a.0) && good(a.1));
            s.aloft.retain(|i, a| (1..Bar::ROWS).contains(&a.row) && a.by.abs() < 1e5 && a.over != *i);
            if !good(s.length) || !good(s.margin) {
                *s = Seen::default();
            }
        }
        for all in [&mut self.widths, &mut self.heights] {
            all.retain(|_, w| w.is_finite());
            all.values_mut().for_each(|w| *w = w.clamp(Bar::SHORTEST, Bar::LONGEST).round());
        }
        // Two programs may have written them. Each app is in one of them, and each has a number of its own.
        let mut seen = std::collections::HashSet::new();
        self.folders.iter_mut().for_each(|f| f.apps.retain(|a| !Folder::is(a) && seen.insert(a.clone())));
        self.folders.retain(|f| !f.apps.is_empty());
        for i in 0..self.folders.len() {
            if self.folders[..i].iter().any(|f| f.id == self.folders[i].id) {
                self.folders[i].id = self.folders.iter().map(|f| f.id).max().unwrap_or(0) + 1;
            }
        }
        self.buttons.truncate(crate::buttons::MOST);
        for i in 0..self.buttons.len() {
            if self.buttons[..i].iter().any(|b| b.id == self.buttons[i].id) {
                self.buttons[i].id = self.free_button();
            }
        }
        self.gap = if self.gap.is_finite() { self.gap.clamp(Bar::GAP_MIN, Bar::GAP_MAX).round() } else { 8.0 };
        self.icon_size = if self.icon_size.is_finite() { self.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 26.0 };
    }
    /// Whether panels open next to the bar instead of growing out of it. At a side they are taller than what they would push away.
    pub fn floats(&self) -> bool {
        self.floating_panels || self.edge.upright()
    }
    pub fn stand(&self, i: Island) -> Stand {
        let i = self.lead(i);
        // At the end of the row, the button for the desktop goes to the corner, where Windows has its own.
        let corner = i == Island::ShowDesktop && self.order.last() == Some(&i);
        self.places.get(&i).copied().unwrap_or(if corner { Stand::End } else { Stand::Middle })
    }
    fn stack_of(&self, i: Island) -> Option<&Vec<Island>> {
        self.stacks.iter().find(|s| s.contains(&i))
    }
    /// The one of its stack that comes first in the row.
    fn lead(&self, i: Island) -> Island {
        self.stack_of(i).and_then(|s| self.order.iter().find(|o| s.contains(o))).copied().unwrap_or(i)
    }
    /// Those of the same place that are on the bar, from the edge of the screen on.
    pub fn column(&self, i: Island) -> Vec<Island> {
        self.stack_of(i).map_or(vec![i], |s| s.iter().filter(|o| self.order.contains(o)).copied().collect())
    }
    /// Everything on the bar, by its places.
    pub fn columns(&self) -> Vec<Vec<Island>> {
        self.order.iter().filter(|i| self.lead(**i) == **i).map(|i| self.column(*i)).collect()
    }
    /// How long an island is meant to be, if somebody has said so.
    pub fn length(&self, i: Island) -> Option<f32> {
        if self.edge.upright() { &self.heights } else { &self.widths }.get(&i).copied()
    }
    /// `None`: as long as what is on it.
    pub fn stretch(&mut self, i: Island, to: Option<f32>) {
        let all = if self.edge.upright() { &mut self.heights } else { &mut self.widths };
        match to {
            Some(w) => drop(all.insert(i, w.clamp(Bar::SHORTEST, Bar::LONGEST).round())),
            None => drop(all.remove(&i)),
        }
    }
    /// The places that stand beside each other, group by group, and where each group is. Until somebody has put something somewhere, that is as
    /// with a bar that keeps its middle in the middle.
    pub fn groups(&self) -> Vec<(f32, Vec<Vec<Island>>)> {
        let all = self.columns();
        if self.spots.is_empty() {
            let part = |s: Stand| all.iter().filter(|c| self.stand(c[0]) == s).cloned().collect::<Vec<_>>();
            let parts = [(0.0, part(Stand::Start)), (0.5, part(Stand::Middle)), (1.0, part(Stand::End))];
            return parts.into_iter().filter(|p| !p.1.is_empty()).collect();
        }
        let mut out: Vec<(f32, Vec<Vec<Island>>)> = vec![];
        let mut ahead = vec![];
        for c in all {
            match (self.spot(&c), out.last_mut()) {
                (Some(at), _) => {
                    ahead.push(c);
                    out.push((at, std::mem::take(&mut ahead)));
                }
                (None, Some(g)) => g.1.push(c),
                (None, None) => ahead.push(c),
            }
        }
        if !ahead.is_empty() {
            out.push((0.5, ahead));
        }
        out
    }
    fn spot(&self, column: &[Island]) -> Option<f32> {
        column.iter().find_map(|i| self.spots.get(i)).copied()
    }
    /// From now on everything stays where it is: these, in this order, as `layout::groups` says. Who cannot be seen right now keeps to the one before it.
    pub fn settle(&mut self, row: &[(Island, Option<f32>)]) {
        let mut all: Vec<(Vec<Island>, Option<f32>)> = row.iter().map(|(i, at)| (self.column(*i), *at)).collect();
        let mut before = None;
        for c in self.columns() {
            if !all.iter().any(|a| a.0.contains(&c[0])) {
                let at = before.and_then(|b| all.iter().position(|a| a.0.contains(&b))).map_or(0, |p| p + 1);
                all.insert(at, (c.clone(), None));
            }
            before = Some(c[0]);
        }
        self.share = Share::Free;
        self.order = all.iter().flat_map(|a| a.0.clone()).collect();
        self.spots = all.iter().filter_map(|a| Some((a.0[0], a.1?))).collect();
        // For when the room is shared again.
        self.places.clear();
        for (at, columns) in self.groups().into_iter().filter(|g| g.0 <= 0.0 || g.0 >= 1.0) {
            let stand = if at <= 0.0 { Stand::Start } else { Stand::End };
            self.places.extend(columns.concat().into_iter().map(|i| (i, stand)));
        }
        if self.order.contains(&Island::ShowDesktop) {
            self.places.entry(Island::ShowDesktop).or_insert(Stand::Middle);
        }
    }
    /// The same for all rows as they are seen, from the edge of the screen on.
    pub fn settle_as(&mut self, rows: &[Vec<Placed<Island>>], room: Room) {
        let Some(low) = rows.first().filter(|r| !r.is_empty()) else { return };
        let there: Vec<Island> = rows.iter().flatten().map(|p| p.kind).collect();
        let aloft = Bar::lifted(rows);
        // Where the room is shared, or the bar is turned, who stands over others is in the middle of them.
        let mut stacks: Vec<Vec<Island>> = low.iter().map(|p| vec![p.kind]).collect();
        for p in rows.iter().skip(1).flatten() {
            if let Some(s) = stacks.iter_mut().find(|s| s[0] == aloft[&p.kind].over && s.len() < Bar::ROWS) {
                s.push(p.kind);
            }
        }
        // Who cannot be seen right now stays with the same ones.
        for was in &self.stacks {
            for i in was.iter().filter(|i| !there.contains(i)) {
                if let Some(s) = stacks.iter_mut().find(|s| s.len() < Bar::ROWS && s.iter().any(|o| was.contains(o))) {
                    s.push(*i);
                }
            }
        }
        self.order.extend(there.iter().filter(|i| !self.order.contains(i)).copied().collect::<Vec<_>>());
        self.stacks = stacks.into_iter().filter(|s| s.len() > 1).collect();
        self.settle(&layout::groups(low, room));
        let was = std::mem::take(self.seen_mut());
        (self.lying, self.standing) = Default::default();
        self.note(rows, room);
        let now = self.order.clone();
        let seen = self.seen_mut();
        seen.away = was.away;
        seen.away.retain(|i, _| !now.contains(i));
        for (i, a) in was.aloft.into_iter().filter(|a| !there.contains(&a.0)) {
            seen.aloft.insert(i, a);
        }
    }
    /// How long everybody is, on a bar nobody has moved anything on since it lies or stands like this.
    pub fn note(&mut self, rows: &[Vec<Placed<Island>>], room: Room) {
        let widths = rows.iter().flatten().map(|p| (p.kind, p.w)).collect();
        *self.seen_mut() = Seen { length: room.length, margin: room.margin, widths, away: Default::default(), rows: true, aloft: Bar::lifted(rows) };
    }
    /// Those above the row at the edge, each over the one there that is nearest.
    fn lifted(rows: &[Vec<Placed<Island>>]) -> BTreeMap<Island, Aloft> {
        let Some(low) = rows.first() else { return Default::default() };
        let mut out = BTreeMap::new();
        for (row, all) in rows.iter().enumerate().skip(1) {
            for p in all {
                let mid = p.x + p.w / 2.0;
                let off = |o: &Placed<Island>| (o.x - mid).max(mid - o.x - o.w).max(0.0);
                if let Some(o) = low.iter().min_by(|a, b| off(a).total_cmp(&off(b))) {
                    out.insert(p.kind, Aloft { row, over: o.kind, by: mid - o.x - o.w / 2.0 });
                }
            }
        }
        out
    }
    /// Whether every row is arranged by itself, by hand. Otherwise those that stand over each other are one thing in the only row there is.
    pub fn by_rows(&self) -> bool {
        self.share == Share::Free && self.seen().rows && !self.seen().widths.is_empty()
    }
    fn aloft(&self, i: Island) -> Option<Aloft> {
        let all = &self.seen().aloft;
        all.get(&i).copied().or_else(|| {
            // Nobody has seen it there yet.
            let c = self.column(i);
            let row = c.iter().position(|o| *o == i).filter(|n| *n > 0 && !all.contains_key(&c[0]))?;
            Some(Aloft { row, over: c[0], by: 0.0 })
        })
    }
    /// In which row an island stands: 0 is the one at the edge of the screen.
    pub fn level(&self, i: Island) -> usize {
        match self.by_rows() {
            true => self.aloft(i).map_or(0, |a| a.row),
            false => self.column(i).iter().position(|o| *o == i).unwrap_or(0),
        }
    }
    /// Where they have been put on a bar of this length, row by row. Empty: not by rows.
    pub fn row_slots(&self, length: f32) -> Vec<Vec<Placed<Island>>> {
        if !self.by_rows() {
            return vec![];
        }
        let (seen, low) = (self.seen(), self.slots(length));
        let room = Room { length, gap: self.gap, margin: seen.margin, share: self.share };
        let mut rows = vec![low];
        for n in 1..self.rows() {
            let one = |i: &Island| {
                let (a, w) = (self.aloft(*i).filter(|a| a.row == n)?, *seen.widths.get(i)?);
                let mid = rows[0].iter().find(|p| p.kind == a.over).map_or(length / 2.0, |p| p.x + p.w / 2.0);
                Some(Placed { kind: *i, x: (mid + a.by - w / 2.0).round(), w })
            };
            let mut row: Vec<_> = self.order.iter().filter_map(one).collect();
            row.sort_by(|a, b| (a.x + a.w / 2.0).total_cmp(&(b.x + b.w / 2.0)));
            rows.push(layout::apart(row, room));
        }
        rows
    }
    pub fn seen(&self) -> &Seen {
        if self.edge.upright() {
            &self.standing
        } else {
            &self.lying
        }
    }
    /// The same for the bar once it is turned.
    pub fn other_seen(&self) -> &Seen {
        if self.edge.upright() {
            &self.lying
        } else {
            &self.standing
        }
    }
    fn seen_mut(&mut self) -> &mut Seen {
        if self.edge.upright() {
            &mut self.standing
        } else {
            &mut self.lying
        }
    }
    /// Where they have been put on a bar of this length, by the first of each place. Empty: nobody has put anything anywhere.
    pub fn slots(&self, length: f32) -> Vec<Placed<Island>> {
        let seen = self.seen();
        if self.share != Share::Free || seen.widths.is_empty() {
            return vec![];
        }
        let item = |c: &Vec<Island>| match seen.rows {
            true => c.iter().find(|i| self.aloft(**i).is_none()).and_then(|i| Some(Item { kind: *i, w: *seen.widths.get(i)? })),
            false => c.iter().filter_map(|i| seen.widths.get(i)).copied().reduce(f32::max).map(|w| Item { kind: c[0], w }),
        };
        let groups: Vec<(f32, Vec<Item<Island>>)> = self.groups().iter().map(|(at, g)| (*at, g.iter().filter_map(item).collect())).collect();
        layout::rest(&groups, Room { length, gap: self.gap, margin: seen.margin, share: self.share })
    }
    /// How the room is shared from now on. What somebody has put somewhere is there again when they want that back.
    pub fn share_room(&mut self, how: Share) {
        self.share = how;
    }
    /// An island goes. If it stood at the head of a group, the next one keeps the place.
    fn hand_over(&mut self, i: Island) {
        let Some(at) = self.spots.remove(&i) else { return };
        let columns = self.columns();
        let Some(n) = columns.iter().position(|c| c.contains(&i)) else { return };
        let heir = columns[n].iter().find(|o| **o != i).or_else(|| columns.get(n + 1).filter(|c| self.spot(c).is_none()).map(|c| &c[0]));
        if let Some(o) = heir {
            self.spots.insert(*o, at);
        }
    }
    /// By itself again, where it is.
    pub fn unstack(&mut self, i: Island) {
        self.hand_over(i);
        self.stacks.iter_mut().for_each(|s| s.retain(|o| *o != i));
        self.stacks.retain(|s| s.len() > 1);
        self.close_ranks();
    }
    /// How many stand over each other where there are most.
    pub fn rows(&self) -> usize {
        if self.by_rows() {
            return self.order.iter().map(|i| self.level(*i) + 1).max().unwrap_or(1);
        }
        self.columns().iter().map(Vec::len).max().unwrap_or(1)
    }
    /// Who shares a place stands next to each other in the row too, and in the same part of the bar. So any of them can go without
    /// the others going with it.
    fn close_ranks(&mut self) {
        let corner = self.stand(Island::ShowDesktop);
        for s in self.stacks.clone() {
            let there: Vec<Island> = s.iter().filter(|i| self.order.contains(i)).copied().collect();
            let Some(at) = self.order.iter().position(|o| there.contains(o)).filter(|_| there.len() > 1) else { continue };
            let stand = self.stand(there[0]);
            self.order.retain(|o| !there.contains(o));
            self.order.splice(at..at, there.iter().copied());
            for i in s {
                self.places.insert(i, stand);
            }
        }
        self.keep_corner(corner);
        // For most the middle goes without saying.
        self.places.retain(|i, s| *s != Stand::Middle || *i == Island::ShowDesktop);
    }
    /// Somebody else may have come to the end of the row.
    fn keep_corner(&mut self, was: Stand) {
        if self.stand(Island::ShowDesktop) != was {
            self.places.insert(Island::ShowDesktop, was);
        }
    }
    /// Put an island over or under others: into the place of `with`, `at` counted from the edge of the screen.
    pub fn stack(&mut self, i: Island, with: Island, at: usize) {
        let mut all: Vec<Island> = self.stack_of(with).cloned().unwrap_or(vec![with]);
        let there: Vec<Island> = self.column(with).into_iter().filter(|o| *o != i).collect();
        if i == with || ![i, with].iter().all(|o| self.order.contains(o)) || there.is_empty() || there.len() >= Bar::ROWS {
            return;
        }
        let stand = self.stand(there[0]);
        self.put(i, stand, Some(there[0]));
        all.retain(|o| *o != i);
        // Whoever is not on the bar right now keeps its place among them as long as there is room.
        let place = there.get(at).and_then(|b| all.iter().position(|o| o == b)).unwrap_or(all.len());
        all.insert(place, i);
        while all.len() > Bar::ROWS {
            let gone = all.iter().rposition(|o| !self.order.contains(o)).unwrap_or(all.len() - 1);
            all.remove(gone);
        }
        self.stacks.retain(|s| !s.contains(&with));
        self.stacks.push(all);
        self.close_ranks();
    }
    /// Put an island before another one, or after all others of that part of the bar. It stands alone then.
    pub fn put(&mut self, i: Island, stand: Stand, before: Option<Island>) {
        self.hand_over(i);
        self.stacks.iter_mut().for_each(|s| s.retain(|o| *o != i));
        self.stacks.retain(|s| s.len() > 1);
        self.move_to(i, stand, before);
        self.close_ranks();
    }
    fn move_to(&mut self, i: Island, stand: Stand, before: Option<Island>) {
        // Nobody comes between those who share a place.
        let before = before.map(|b| self.lead(b)).filter(|b| *b != i);
        let corner = self.stand(Island::ShowDesktop);
        self.order.retain(|o| *o != i);
        let last = |s: Stand| self.order.iter().rposition(|o| self.stand(*o) == s).map(|p| p + 1);
        let at = before.and_then(|b| self.order.iter().position(|o| *o == b)).or_else(|| last(stand)).unwrap_or(match stand {
            Stand::Start => 0,
            Stand::Middle => last(Stand::Start).unwrap_or(0),
            Stand::End => self.order.len(),
        });
        self.order.insert(at, i);
        if !self.spots.is_empty() {
            // Before the head of a group it is the head, and alone at an end it begins one there.
            let head = before.and_then(|b| self.column(b).into_iter().find_map(|b| self.spots.remove(&b)));
            let alone = !self.order.iter().any(|o| *o != i && self.stand(*o) == stand);
            let end = match stand {
                Stand::Start => Some(0.0),
                Stand::End => Some(1.0),
                Stand::Middle => None,
            };
            if let Some(at) = head.or(end.filter(|_| alone)) {
                self.spots.insert(i, at);
            }
        }
        if i != Island::ShowDesktop && self.stand(Island::ShowDesktop) != corner {
            self.places.insert(Island::ShowDesktop, corner);
        }
        // For most the middle goes without saying.
        self.places.remove(&i);
        if self.stand(i) != stand {
            self.places.insert(i, stand);
        }
    }
    /// Take an island in or leave it out. One that comes back goes where it stood.
    pub fn show(&mut self, i: Island, on: bool) {
        // Where everybody has a place of their own, nobody else moves.
        let seen = self.seen().clone();
        let room = Room { length: seen.length, gap: self.gap, margin: seen.margin, share: self.share };
        let mut rows = self.row_slots(seen.length);
        let at = rows.iter().enumerate().find_map(|(r, row)| Some((r, row.iter().position(|p| p.kind == i)?)));
        if let Some((r, n)) = at.filter(|_| !on) {
            let p = rows[r].remove(n);
            layout::fall(&mut rows, room);
            if !rows.is_empty() {
                let aloft = self.aloft(i);
                self.order.retain(|o| *o != i);
                self.settle_as(&rows, room);
                let seen = self.seen_mut();
                seen.away.insert(i, (p.x, p.w));
                // In which row it was.
                seen.aloft.extend(aloft.map(|a| (i, a)));
                return;
            }
        }
        if let Some((x, w)) = seen.away.get(&i).copied().filter(|_| on && !rows.is_empty() && !self.order.contains(&i)) {
            let mut r = seen.aloft.get(&i).map_or(0, |a| a.row).min(rows.len());
            while r > 0 && !layout::stands(&rows[r - 1], x, w) {
                r -= 1;
            }
            if r == rows.len() {
                rows.push(vec![]);
            }
            if layout::fits(&rows[r], w, room) {
                layout::put_in(&mut rows[r], Placed { kind: i, x, w }, room);
                return self.settle_as(&rows, room);
            }
        }
        if on && self.column(i).iter().any(|o| *o != i) {
            // Back to those it shared a place with.
            if !self.order.contains(&i) {
                self.order.push(i);
                self.close_ranks();
            }
        } else if on {
            // Where Windows has it: next to Start.
            let before = (i == Island::Search).then_some(Island::Apps).filter(|b| self.stand(*b) == self.stand(i));
            self.put(i, self.stand(i), before);
        } else {
            self.hand_over(i);
            self.order.retain(|o| *o != i);
        }
    }
    /// As it came.
    pub fn arrange_again(&mut self) {
        let new = Bar::default();
        (self.edge, self.order, self.places, self.stacks, self.folders) = (new.edge, new.order, new.places, new.stacks, new.folders);
        (self.gap, self.share) = (new.gap, new.share);
        (self.spots, self.widths, self.heights) = (new.spots, new.widths, new.heights);
        (self.lying, self.standing) = (new.lying, new.standing);
        for i in std::mem::take(&mut self.tray_pins) {
            self.toggle_tray_pin(&i);
        }
    }
    /// Pin an icon at a place among `shown`, the others that can be seen; it may be pinned already. Pins of programs that do not run keep theirs.
    pub fn place_tray_pin(&mut self, key: &str, shown: &[String], at: usize) {
        self.tray_pins.retain(|k| k != key);
        let place = |k: &String| self.tray_pins.iter().position(|p| p == k);
        let i = shown.get(at).and_then(place).or_else(|| shown.last().and_then(place).map(|i| i + 1)).unwrap_or(self.tray_pins.len());
        self.tray_pins.insert(i, key.to_owned());
        self.show_tray();
    }
    fn free_button(&self) -> u32 {
        self.buttons.iter().map(|b| b.id).max().unwrap_or(0) + 1
    }
    /// One more button, to be filled in. The first one brings the island with it.
    pub fn add_button(&mut self) {
        if self.buttons.len() < crate::buttons::MOST {
            self.buttons.push(Button { id: self.free_button(), ..Default::default() });
            self.show(Island::Buttons, true);
        }
    }
    /// The last one takes the island with it.
    pub fn remove_button(&mut self, id: u32) {
        self.buttons.retain(|b| b.id != id);
        if self.buttons.is_empty() {
            self.show(Island::Buttons, false);
        }
    }
    pub fn move_button(&mut self, id: u32, by: isize) {
        if let Some((at, to)) = self.buttons.iter().position(|b| b.id == id).and_then(|at| Some((at, at.checked_add_signed(by)?))).filter(|m| m.1 < self.buttons.len()) {
            self.buttons.swap(at, to);
        }
    }
    fn show_tray(&mut self) {
        if !self.order.contains(&Island::Tray) {
            let at = self.order.iter().position(|i| *i == Island::Status).unwrap_or(0);
            self.order.insert(at, Island::Tray);
        }
    }
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            self.show_tray();
        }
    }
}

impl Bar {
    pub fn folder(&self, key: &str) -> Option<&Folder> {
        self.folders.iter().find(|f| f.key() == key)
    }
    /// The folder an app is in.
    pub fn folder_of(&self, app: &str) -> Option<&Folder> {
        self.folders.iter().find(|f| f.apps.iter().any(|a| a == app))
    }
    pub fn take_out(&mut self, app: &str) {
        self.folders.iter_mut().for_each(|f| f.apps.retain(|a| a != app));
    }
    /// Put an app into a folder, at that place among the others in there.
    pub fn put_in(&mut self, key: &str, app: &str, at: usize) {
        if self.folder(key).is_none() {
            return;
        }
        self.take_out(app);
        if let Some(f) = self.folders.iter_mut().find(|f| f.key() == key) {
            f.apps.insert(at.min(f.apps.len()), app.to_owned());
        }
    }
    /// Put an app together with what another button stands for: into that folder, or into a new one with that app.
    pub fn join(&mut self, app: &str, with: &str) {
        if app == with || Folder::is(app) {
            return;
        }
        if Folder::is(with) {
            return self.put_in(with, app, usize::MAX);
        }
        self.take_out(app);
        self.take_out(with);
        let id = self.folders.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        self.folders.push(Folder { id, name: String::new(), apps: vec![with.to_owned(), app.to_owned()], pair: false });
    }
    /// Two apps behind one button, the first one on the left.
    pub fn pair(&mut self, one: &str, other: &str) {
        if one == other || Folder::is(one) || Folder::is(other) {
            return;
        }
        self.join(other, one);
        self.folders.iter_mut().filter(|f| f.apps == [one, other]).for_each(|f| f.pair = true);
        self.tidy_folders();
    }
    /// One app alone needs no folder.
    pub fn tidy_folders(&mut self) {
        self.folders.retain(|f| f.apps.len() > 1);
    }
}

impl Bar {
    /// How many can stand over each other.
    pub const ROWS: usize = 4;
    /// What an island can be pulled to. It is never shorter than the least there is on it.
    pub const SHORTEST: f32 = 36.0;
    pub const LONGEST: f32 = 4000.0;
    pub const GAP_MIN: f32 = 2.0;
    pub const GAP_MAX: f32 = 60.0;
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    /// Who finds them: whatever is there and quickest, or only Windows.
    pub finder: FindWith,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    /// Keep the banners of Windows out of sight while the pill shows the same.
    pub hide_banners: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    pub devices: Devices,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    /// Names of programs, or whole paths.
    pub exes: Vec<String>,
}
impl Games {
    /// Whether the user has said that this program is a game. A name alone stands for a program in any folder.
    pub fn has(&self, exe: &str) -> bool {
        let exe = exe.to_lowercase();
        self.exes.iter().any(|e| {
            let e = whole_name(e).to_lowercase();
            // "Cyberpunk 2077" is how people write Cyberpunk2077.exe.
            let alone = !e.contains('\\') && bare(&e) == bare(exe.rsplit('\\').next().unwrap_or(""));
            !e.is_empty() && (alone || exe.strip_suffix(&e).is_some_and(|rest| rest.is_empty() || rest.ends_with('\\')))
        })
    }
    /// Take down what somebody has typed, chosen or pasted. `false` if it is nothing new.
    pub fn add(&mut self, text: &str) -> bool {
        // Explorer copies paths in quotes.
        let t = whole_name(&text.trim().trim_matches('"').trim().replace('/', "\\"));
        let same = |e: &str| {
            let e = whole_name(e);
            e.eq_ignore_ascii_case(&t) || !e.contains('\\') && !t.contains('\\') && bare(&e) == bare(&t)
        };
        let new = !t.is_empty() && !self.exes.iter().any(|e| same(e));
        if new {
            self.exes.push(t);
        }
        new
    }
}
/// With the ending programs have, which few people type.
fn whole_name(t: &str) -> String {
    let ends = t.len() >= 4 && t.is_char_boundary(t.len() - 4) && t[t.len() - 4..].eq_ignore_ascii_case(".exe");
    if t.is_empty() || ends {
        t.into()
    } else {
        format!("{t}.exe")
    }
}
/// The letters and digits of a name, in small.
fn bare(name: &str) -> String {
    name.chars().filter(|c| !matches!(c, ' ' | '-' | '_')).flat_map(char::to_lowercase).collect()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    /// Read what the Claude app and Claude Code tell.
    pub claude: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: crate::i18n::AUTO.into(),
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            clock: Clock::Auto,
            week_starts_monday: true,
            welcomed: false,
            updates: true,
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            tint: 0.62,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            places: BTreeMap::new(),
            stacks: vec![],
            spots: BTreeMap::new(),
            lying: Seen::default(),
            standing: Seen::default(),
            widths: BTreeMap::new(),
            heights: BTreeMap::new(),
            order: vec![Disk, Memory, Cpu, Status, Pill, Apps, Ai],
            gap: 8.0,
            share: Share::Middle,
            search: SearchShows::Box,
            all_screens: true,
            apps_on: AppsOn::Everywhere,
            floating_panels: false,
            hide: Hide::Never,
            reserve_space: true,
            icon_size: 26.0,
            magnify: true,
            middle_click_closes: false,
            labels: true,
            disk: DiskShows::Free,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            tray_pins: vec![],
            folders: vec![],
            buttons: vec![],
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, finder: FindWith::Auto, recent: true, all_apps: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: true, hide_banners: true, codes: true, seconds: 6, agents: Agents::Off, devices: Devices::Low, shots: true, muted: vec![] }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, claude: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        Self::read(text, &Config::default()).0
    }
    /// The parts that are not in it stay as they are `now`. Also gives the names of what makes no sense, which is left out.
    pub fn read(text: &str, now: &Config) -> (Config, Vec<String>) {
        let mut lost = vec![];
        let Ok(t) = text.parse::<toml::Table>() else { return (now.clone(), lost) };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize + Clone>(t: &toml::Table, k: &str, now: &T, lost: &mut Vec<String>) -> T {
            let Some(v) = t.get(k) else { return now.clone() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            if !v.is_table() {
                lost.push(k.into());
                return now.clone();
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                    continue;
                }
                lost.push(format!("{k}.{key}"));
                // Of a list, only the entries: a newer version may know more parts of the bar than this one.
                let fits = |v: toml::Value| toml::Value::Table([(key.clone(), v)].into_iter().collect()).try_into::<T>().is_ok();
                let part = match val {
                    toml::Value::Array(a) => toml::Value::Array(a.iter().filter(|x| fits(vec![(*x).clone()].into())).cloned().collect()),
                    toml::Value::Table(t) => {
                        toml::Value::Table(t.iter().filter(|(a, b)| fits(toml::Value::Table([((*a).clone(), (*b).clone())].into_iter().collect()))).map(|(a, b)| (a.clone(), b.clone())).collect())
                    }
                    _ => continue,
                };
                if fits(part.clone()) {
                    good.insert(key.clone(), part);
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general", &now.general, &mut lost),
            look: section(&t, "look", &now.look, &mut lost),
            bar: section(&t, "bar", &now.bar, &mut lost),
            home: section(&t, "home", &now.home, &mut lost),
            weather: section(&t, "weather", &now.weather, &mut lost),
            search: section(&t, "search", &now.search, &mut lost),
            alerts: section(&t, "alerts", &now.alerts, &mut lost),
            games: section(&t, "games", &now.games, &mut lost),
            feeds: section(&t, "feeds", &now.feeds, &mut lost),
            ai: section(&t, "ai", &now.ai, &mut lost),
            profiles: section(&t, "profiles", &now.profiles, &mut lost),
            windows: section(&t, "windows", &now.windows, &mut lost),
            clock: section(&t, "clock", &now.clock, &mut lost),
            board: section(&t, "board", &now.board, &mut lost),
            battery: section(&t, "battery", &now.battery, &mut lost),
            stickies: section(&t, "stickies", &now.stickies, &mut lost),
        };
        c.repair();
        (c, lost)
    }
    /// Does anything need the notifications of other programs? If not, nobody reads them.
    pub fn reads_notifications(&self) -> bool {
        self.home.notifications || self.alerts.in_pill || self.alerts.codes
    }
    /// The banners of Windows would only say what the pill says.
    pub fn hides_banners(&self) -> bool {
        self.alerts.hide_banners && self.alerts.in_pill
    }
    pub fn repair(&mut self) {
        // A language this version does not have, from a newer one or a typo, follows the system.
        if crate::i18n::find(&self.general.language).is_none() {
            self.general.language = crate::i18n::AUTO.into();
        }
        self.bar.repair();
        self.clock.repair();
        self.profiles.repair();
        crate::layouts::repair(&mut self.windows.layouts);
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { 0.62 };
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    /// Where nobody knows what the person had chosen: nothing that is copied is kept, and nobody is asked for anything over the network.
    pub fn careful(mut self) -> Config {
        self.feeds.clipboard = false;
        self.general.updates = false;
        self
    }
    /// Whether it follows the rules of TOML. If it does not, `parse` gives the default.
    pub fn understood(text: &str) -> bool {
        text.parse::<toml::Table>().is_ok()
    }
    /// Whether somebody has written it down as settings: at least one part of them is in it.
    pub fn recognised(text: &str) -> bool {
        let known = toml::Table::try_from(Config::default()).unwrap_or_default();
        text.parse::<toml::Table>().is_ok_and(|t| t.iter().any(|(k, v)| v.is_table() && known.contains_key(k)))
    }
    /// What `parse` reads.
    pub fn text(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }
    /// `text` was written by a version that does not know all of it. What it left out comes back from `kept`, the settings from
    /// before that. `None` if nothing is missing.
    pub fn regain(text: &str, kept: &str) -> Option<Config> {
        let (mut now, mut kept) = (text.parse::<toml::Table>().ok()?, kept.parse::<toml::Table>().ok()?);
        // What is always written down. Other things may be missing on purpose.
        let always = toml::Table::try_from(Config::default()).unwrap_or_default();
        let mut missing = false;
        for (k, v) in &always {
            let Some(was) = kept.remove(k) else { continue };
            let Some(toml::Value::Table(there)) = now.get_mut(k) else {
                now.insert(k.clone(), was);
                missing = true;
                continue;
            };
            let toml::Value::Table(mut was) = was else { continue };
            for key in v.as_table().into_iter().flat_map(|t| t.keys()).filter(|key| !there.contains_key(*key)).cloned().collect::<Vec<_>>() {
                missing |= was.remove(&key).map(|x| there.insert(key, x)).is_some();
            }
            // A row with an island it does not know was no row to it, and it began with a new one.
            if missing && k == "bar" && there.get("order") == always["bar"].get("order") {
                there.extend(was.remove("order").map(|o| ("order".to_owned(), o)));
                there.extend(was.remove("places").map(|p| ("places".to_owned(), p)));
            }
        }
        missing.then(|| Config::parse(&now.to_string()))
    }
    /// Some apps go by another name now. `mend` gives the new ones for a list of old ones.
    pub fn mend(&mut self, mend: impl Fn(&[String]) -> Vec<String>) {
        let one = |a: &mut String| {
            if let Some(new) = mend(std::slice::from_ref(a)).pop().filter(|_| !a.is_empty()) {
                *a = new;
            }
        };
        for bar in std::iter::once(&mut self.bar).chain(self.profiles.list.iter_mut().map(|p| &mut p.bar)) {
            for list in bar.pins.iter_mut().chain(&mut bar.start_pins).chain([&mut bar.hidden_apps]).chain(bar.folders.iter_mut().map(|f| &mut f.apps)) {
                *list = mend(list);
            }
            bar.icons = std::mem::take(&mut bar.icons).into_iter().map(|(mut a, icon)| (one(&mut a), (a, icon)).1).collect();
            bar.repair();
        }
        self.profiles.list.iter_mut().for_each(|p| one(&mut p.app));
        self.windows.layouts.iter_mut().flat_map(|l| &mut l.places).for_each(|p| one(&mut p.app));
    }
    /// The settings of somebody else, together with what has been changed here since `base`, the last ones both knew. Where both
    /// have changed the same thing, the change made here wins; of a list it is the single entries that count.
    pub fn merge(base: &Config, mine: &Config, theirs: &Config) -> Config {
        fn table(c: &Config) -> toml::Table {
            toml::Table::try_from(c).unwrap_or_default()
        }
        fn list(base: &[toml::Value], mine: &[toml::Value], theirs: &[toml::Value]) -> Vec<toml::Value> {
            let stays = mine.iter().filter(|x| theirs.contains(x) || !base.contains(x));
            stays.chain(theirs.iter().filter(|x| !base.contains(x) && !mine.contains(x))).cloned().collect()
        }
        fn put(base: &toml::Table, mine: &toml::Table, theirs: &mut toml::Table) {
            for k in base.keys().filter(|k| !mine.contains_key(*k)) {
                theirs.remove(k);
            }
            for (k, v) in mine.iter().filter(|(k, v)| base.get(*k) != Some(v)) {
                match (v, base.get(k), theirs.get_mut(k)) {
                    (toml::Value::Table(m), b, Some(toml::Value::Table(t))) => put(b.and_then(|b| b.as_table()).unwrap_or(&toml::Table::new()), m, t),
                    (toml::Value::Array(m), Some(toml::Value::Array(b)), Some(toml::Value::Array(t))) => *t = list(b, m, t),
                    _ => drop(theirs.insert(k.clone(), v.clone())),
                }
            }
        }
        let mut all = table(theirs);
        put(&table(base), &table(mine), &mut all);
        Config::parse(&all.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_a_newer_version_knows_costs_only_that() {
        let (c, lost) = Config::read("[bar]\nedge = \"left\"\norder = [\"apps\", \"later\", \"pill\", \"cpu\"]\n[bar.places]\nlater = \"end\"\ncpu = \"end\"", &Config::default());
        assert_eq!((c.bar.edge, c.bar.order), (Edge::Left, vec![Island::Status, Island::Apps, Island::Pill, Island::Cpu]));
        assert_eq!((c.bar.places, lost), ([(Island::Cpu, Stand::End)].into(), vec!["bar.order".to_string(), "bar.places".into()]));
        let c = Config::parse("[profiles]\n[[profiles.list]]\nid = 1\n[[profiles.list]]\nid = 2\nfrom = 99999");
        assert_eq!(c.profiles.list.iter().map(|p| p.id).collect::<Vec<_>>(), [1]);
    }
    #[test]
    fn islands_can_share_a_place() {
        use Island::*;
        let mut b = Config::parse("[bar]\norder = [\"disk\", \"memory\", \"cpu\", \"status\", \"pill\", \"apps\", \"show-desktop\"]").bar;
        assert_eq!((b.order.len(), b.rows(), b.columns().len()), (7, 1, 7), "{:?}", b.order);
        b.stack(Cpu, Disk, 1);
        assert_eq!((b.column(Disk), b.column(Cpu), b.rows()), (vec![Disk, Cpu], vec![Disk, Cpu], 2));
        assert_eq!(b.columns(), [vec![Disk, Cpu], vec![Memory], vec![Status], vec![Pill], vec![Apps], vec![ShowDesktop]]);
        // Under both of them, then between.
        b.stack(Memory, Cpu, 0);
        assert_eq!(b.column(Cpu), [Memory, Disk, Cpu]);
        b.stack(Memory, Cpu, 1);
        assert_eq!(b.column(Cpu), [Disk, Memory, Cpu]);
        let c = Config { bar: b.clone(), ..Default::default() };
        assert_eq!(Config::parse(&c.text()), c);
        // All of them stand where the first one does, and whoever goes leaves the others there.
        b.put(Status, Stand::Start, None);
        b.stack(Cpu, Status, 1);
        assert_eq!((b.stand(Cpu), b.stand(Status), b.stand(Disk)), (Stand::Start, Stand::Start, Stand::Middle));
        b.put(Status, Stand::End, None);
        assert_eq!((b.stand(Cpu), b.stand(Status), b.order[0]), (Stand::Start, Stand::End, Cpu));
        assert_eq!(b.stacks, [vec![Disk, Memory]], "one alone is no stack");
        // In the corner, and out of it again.
        assert_eq!(b.stand(ShowDesktop), Stand::End);
        b.stack(Cpu, ShowDesktop, 1);
        assert_eq!((b.stand(Cpu), b.stand(ShowDesktop)), (Stand::End, Stand::End));
        b.put(Cpu, Stand::Middle, Some(Memory));
        assert_eq!((b.stand(Cpu), b.stand(ShowDesktop), b.column(Memory)), (Stand::Middle, Stand::End, vec![Disk, Memory]));
        assert_eq!(b.columns()[..2], [vec![Cpu], vec![Disk, Memory]], "nobody comes between them");
        // Left out, and back to where it was.
        b.show(Disk, false);
        assert_eq!((b.rows(), b.column(Memory)), (1, vec![Memory]));
        b.show(Disk, true);
        assert_eq!(b.column(Memory), [Disk, Memory]);
        // Not onto itself, not onto what is not there, and not without end.
        let was = b.clone();
        b.stack(Disk, Disk, 0);
        b.stack(Wallpaper, Disk, 0);
        b.stack(Disk, Wallpaper, 0);
        assert_eq!(b, was);
        b.stack(Cpu, Disk, 9);
        b.stack(Status, Disk, 9);
        b.stack(Apps, Disk, 9);
        assert_eq!((b.column(Disk), b.column(Apps)), (vec![Disk, Memory, Cpu, Status], vec![Apps]));
        b.arrange_again();
        assert_eq!((b.rows(), b.stacks.len()), (1, 0));
    }
    #[test]
    fn who_is_hidden_comes_back_to_its_place() {
        use Island::*;
        let room = Room { length: 1000.0, gap: 8.0, margin: 8.0, share: Share::Free };
        let mut b = Bar { order: vec![Memory, Disk, Pill, Apps, Status, Tray], ..Default::default() };
        let row = [(Disk, 100.0, 60.0), (Memory, 200.0, 50.0), (Pill, 400.0, 200.0), (Apps, 608.0, 100.0), (Status, 892.0, 100.0)].map(|(kind, x, w)| Placed { kind, x, w });
        b.settle_as(&[row.to_vec()], room);
        let near = |b: &Bar, want: &[Placed<Island>]| {
            let now = b.slots(1000.0);
            assert_eq!(now.iter().map(|p| p.kind).collect::<Vec<_>>(), want.iter().map(|p| p.kind).collect::<Vec<_>>());
            assert!(now.iter().zip(want).all(|(a, b)| (a.x - b.x).abs() <= 3.0), "{now:?} {want:?}");
        };
        near(&b, &row);
        for i in [Memory, Disk, Pill] {
            b.show(i, false);
            assert!(!b.order.contains(&i));
            near(&b, &row.into_iter().filter(|p| p.kind != i).collect::<Vec<_>>());
            b.show(i, true);
            near(&b, &row);
        }
        // Two of them, and in another order.
        b.show(Memory, false);
        b.show(Disk, false);
        let c = Config { bar: b.clone(), ..Default::default() };
        assert_eq!(Config::parse(&c.text()), c);
        b.show(Memory, true);
        b.show(Disk, true);
        near(&b, &row);
        // On a bar on another side nobody knows how long they are.
        b.edge = Edge::Left;
        assert!(b.slots(1000.0).is_empty());
    }
    #[test]
    fn islands_stay_where_they_were_put() {
        use Island::*;
        let mut b = Bar { order: vec![Disk, Memory, Tray, Pill, Apps, Status, ShowDesktop], ..Default::default() };
        b.share_room(Share::Free);
        assert_eq!(b.groups(), [(0.5, vec![vec![Disk], vec![Memory], vec![Tray], vec![Pill], vec![Apps], vec![Status]]), (1.0, vec![vec![ShowDesktop]])], "as before");
        // The memory goes behind the apps. Of the tray there is nothing to see right now: it stays with who was before it.
        b.settle(&[(Disk, Some(0.0)), (Pill, Some(0.4)), (Apps, None), (Memory, Some(0.7)), (Status, Some(1.0)), (ShowDesktop, None)]);
        assert_eq!(b.order, [Disk, Pill, Apps, Memory, Tray, Status, ShowDesktop]);
        assert_eq!(b.groups().iter().map(|g| (g.0, g.1.concat())).collect::<Vec<_>>(), [(0.0, vec![Disk]), (0.4, vec![Pill, Apps]), (0.7, vec![Memory, Tray]), (1.0, vec![Status, ShowDesktop])]);
        assert_eq!([Disk, Pill, Memory, Status, ShowDesktop].map(|i| b.stand(i)), [Stand::Start, Stand::Middle, Stand::Middle, Stand::End, Stand::End]);
        let c = Config { bar: b.clone(), ..Default::default() };
        assert_eq!(Config::parse(&c.text()), c);
        // Who goes leaves the place to the next one of its group, and one that comes back stands beside the others.
        let heads = |b: &Bar| b.groups().iter().map(|g| (g.0, g.1[0][0])).collect::<Vec<_>>();
        b.show(Memory, false);
        assert_eq!(heads(&b), [(0.0, Disk), (0.4, Pill), (0.7, Tray), (1.0, Status)]);
        b.show(Disk, false);
        assert_eq!(heads(&b), [(0.4, Pill), (0.7, Tray), (1.0, Status)]);
        b.show(Disk, true);
        assert_eq!(heads(&b)[0], (0.0, Disk), "back in its corner");
        b.show(Search, true);
        assert_eq!(b.groups()[1].1, [vec![Pill], vec![Search], vec![Apps]]);
        // Over each other they are in one place, and it stays when one of them goes.
        b.stack(Cpu, Pill, 0);
        b.show(Cpu, true);
        b.stack(Cpu, Pill, 0);
        assert_eq!((b.column(Pill), b.groups()[1].0), (vec![Cpu, Pill], 0.4));
        b.unstack(Pill);
        assert_eq!((b.column(Pill), b.groups()[1].0, b.groups()[1].1.len()), (vec![Pill], 0.4, 4));
        // Another way to share the room, and back.
        let was = b.clone();
        b.share_room(Share::Middle);
        b.share_room(Share::Free);
        assert_eq!(b, was);
        // From elsewhere: numbers that are none.
        let c = Config::parse("[bar]\nshare = \"free\"\n[bar.spots]\npill = nan\napps = 7.0\n[bar.widths]\napps = inf\npill = 1.0");
        assert_eq!((c.bar.spots, c.bar.widths), ([(Apps, 1.0)].into(), [(Pill, Bar::SHORTEST)].into()));
        b.stretch(Apps, Some(300.4));
        assert_eq!((b.length(Apps), Bar { edge: Edge::Left, ..b.clone() }.length(Apps)), (Some(300.0), None));
        b.arrange_again();
        assert_eq!(b, Bar::default());
    }
    #[test]
    fn stacks_from_anywhere_are_put_in_order() {
        use Island::*;
        // Somebody wrote it by hand: one twice, one alone, one that is not on the bar.
        let b = Config::parse(
            "[bar]\norder = [\"disk\", \"pill\", \"cpu\", \"apps\", \"status\"]\nstacks = [[\"cpu\", \"disk\", \"cpu\"], [\"disk\", \"pill\"], [\"gpu\", \"apps\"]]\n[bar.places]\ndisk = \"start\"",
        )
        .bar;
        assert_eq!(b.stacks, [vec![Cpu, Disk], vec![Gpu, Apps]]);
        assert_eq!((b.order.as_slice(), b.stand(Cpu), b.rows()), ([Cpu, Disk, Pill, Apps, Status].as_slice(), Stand::Start, 2));
        // Two programs that both have changed them.
        let base = Config { bar: b.clone(), ..Default::default() };
        let (mut mine, mut theirs) = (base.clone(), base.clone());
        mine.bar.stack(Status, Pill, 1);
        theirs.bar.gap = 20.0;
        let all = Config::merge(&base, &mine, &theirs).bar;
        assert_eq!((all.gap, all.column(Pill), all.column(Cpu)), (20.0, vec![Pill, Status], vec![Cpu, Disk]));
    }
    #[test]
    fn there_and_back_to_an_older_version_loses_nothing() {
        let mut c = Config::default();
        c.bar.order.insert(1, Island::Gpu);
        c.bar.places.insert(Island::Gpu, Stand::Start);
        c.bar.join("a", "b");
        c.profiles.add(&c.bar, "Everyday", "Work");
        c.windows.layouts.push(crate::layouts::Layout { id: 1, name: "Mine".into(), places: vec![Default::default()] });
        c.look.tint = 0.4;
        let kept = c.text();
        assert_eq!(Config::regain(&kept, &kept), None);
        // The older one knows neither the island nor the sections, and something is changed there.
        let mut old: toml::Table = kept.parse().unwrap();
        old.remove("profiles");
        old.remove("windows");
        let bar = old["bar"].as_table_mut().unwrap();
        bar.remove("folders");
        bar.remove("places");
        bar.insert("order".into(), toml::Value::try_from(Bar::default().order).unwrap());
        bar.insert("icon_size".into(), 30.0.into());
        c.bar.icon_size = 30.0;
        assert_eq!(Config::regain(&old.to_string(), &kept), Some(c.clone()));
        // An order that was made there stays.
        old["bar"].as_table_mut().unwrap().insert("order".into(), vec!["pill", "apps", "status"].into());
        let back = Config::regain(&old.to_string(), &kept).unwrap();
        assert_eq!((back.bar.order.len(), back.profiles, back.bar.folders), (3, c.profiles, c.bar.folders));
        // Without pins of one's own nothing is missing, whatever was pinned before.
        let mut had = Config::default();
        had.bar.pins = Some(vec!["x".into()]);
        assert_eq!(Config::regain(&Config::default().text(), &had.text()), None);
        assert_eq!(Config::regain("not = [toml", &kept), None);
    }
    #[test]
    fn an_app_with_another_name_is_found_everywhere() {
        let mut c = Config::default();
        let old = || "old".to_string();
        c.bar.pins = Some(vec!["web".into(), old()]);
        c.bar.icons.insert(old(), "one.png".into());
        c.bar.hidden_apps = vec![old()];
        c.bar.join("web", "old");
        c.profiles.add(&c.bar, "Everyday", "Work");
        c.profiles.list[0].app = old();
        c.windows.layouts.push(crate::layouts::Layout { id: 1, name: "Mine".into(), places: vec![crate::layouts::Place { app: old(), ..Default::default() }] });
        c.mend(|v| v.iter().map(|a| if a == "old" { "new".into() } else { a.clone() }).collect());
        assert!(!c.text().contains("\"old\""), "{}", c.text());
        assert_eq!((c.bar.folders[0].apps.concat(), c.profiles.list[0].app.as_str(), c.profiles.list[1].app.as_str()), ("newweb".into(), "new", ""));
        let same = c.clone();
        c.mend(|v| v.to_vec());
        assert_eq!(c, same);
    }
    #[test]
    fn a_floating_clock_is_never_out_of_bounds() {
        let c = Config::parse("[clock]\nshow = true\nface = \"sundial\"\nsize = 90.0\nopacity = 0.0\ncolor = \"red\"\nback = \"accent\"").clock;
        assert_eq!((c.show, c.face, c.size, c.opacity), (true, Face::Digital, Floating::SIZE_MAX, Floating::OPACITY_MIN), "one can always see it");
        assert_eq!((c.color.as_str(), c.back.as_str()), ("", "accent"));
        assert_eq!(Config::parse("[clock]\nsize = nan").clock.size, 1.0);
        assert!(!Config::default().clock.show && !Config::default().board.show, "nobody gets one without asking");
        assert!(Config::parse("[board]\nshow = true").board.show);
        let b = Config::parse("[battery]\nshow = true").battery;
        assert!(!Config::default().battery.show && b.show && b.time && b.over && !b.through);
        // It survives a while with a version that does not know it.
        let mut had = Config::default();
        (had.clock.show, had.clock.color) = (true, "#ff8800".into());
        let mut old: toml::Table = Config::default().text().parse().unwrap();
        old.remove("clock");
        assert_eq!(Config::regain(&old.to_string(), &had.text()), Some(had));
    }
    #[test]
    fn a_notification_is_seen_once() {
        // Also for those whose settings are from before there was a choice.
        let mut c = Config::parse("[alerts]\nseconds = 4");
        assert!(c.hides_banners());
        c.alerts.in_pill = false;
        assert!(!c.hides_banners(), "or it would be seen nowhere");
        c = Config::parse("[alerts]\nhide_banners = false");
        assert!(!c.hides_banners());
    }
    #[test]
    fn a_game_is_known_by_its_path_or_its_name_and_listed_once() {
        let mut g = Games { step_aside: true, exes: vec![] };
        assert!(g.add(r#" "C:\Games\Tide\One.exe" "#) && g.add("two.exe"));
        assert!(!g.add(r"c:\games\tide\one.EXE") && !g.add("TWO.exe") && !g.add("  ") && !g.add("\"\""));
        assert_eq!(g.exes, [r"C:\Games\Tide\One.exe", "two.exe"]);
        assert!(g.has(r"c:\games\tide\one.exe") && g.has(r"D:\Elsewhere\Two.exe"));
        assert!(!g.has(r"D:\Elsewhere\one.exe"), "that one was given with its folder");
        assert!(!g.has(r"C:\Tools\network-two.exe"), "only the end of its name is the same");
        assert!(!Games { step_aside: true, exes: vec![String::new()] }.has(r"C:\a.exe"));
        // Slashes the other way round, and a part of a path as it could be written into the file by hand.
        assert!(g.add("E:/Play/three.exe") && g.has(r"E:\play\three.exe"));
        assert!(Games { step_aside: true, exes: vec![r"Tide\four.exe".into()] }.has(r"C:\Games\Tide\four.exe"));
    }
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn changes_from_two_places_both_count() {
        let base = Config::parse("[ai.accounts]\na = \"bar\"\nb = \"bar\"");
        let change = |f: &dyn Fn(&mut Config)| {
            let mut c = base.clone();
            f(&mut c);
            c
        };
        let mine = change(&|c| {
            c.look.theme = Theme::Light;
            c.bar.icon_size = 20.0;
            c.bar.pins = Some(vec!["x".into()]);
            c.ai.accounts.remove("a");
            c.bar.icons.insert("app".into(), "one.png".into());
        });
        let theirs = change(&|c| {
            c.look.tint = 0.9;
            c.bar.icon_size = 30.0;
            c.home.focus_minutes = 45;
            c.ai.accounts.insert("b".into(), Seat::Hidden);
            c.bar.icons.insert("other".into(), "two.png".into());
        });
        let all = Config::merge(&base, &mine, &theirs);
        assert_eq!((all.look.theme, all.look.tint, all.home.focus_minutes), (Theme::Light, 0.9, 45));
        assert_eq!(all.bar.icon_size, 20.0, "for the same thing the one who asks wins");
        assert_eq!(all.bar.pins, Some(vec!["x".into()]));
        assert_eq!(all.ai.accounts, BTreeMap::from([("b".into(), Seat::Hidden)]));
        assert_eq!(all.bar.icons.len(), 2);
        // What is taken away stays away, whoever does it.
        let without = change(&|c| c.ai.accounts.clear());
        assert!(Config::merge(&base, &base, &without).ai.accounts.is_empty());
        assert!(Config::merge(&base, &without, &base).ai.accounts.is_empty());
        let pinned = change(&|c| c.bar.pins = Some(vec![]));
        assert_eq!(Config::merge(&pinned, &base, &pinned).bar.pins, None);
        // A list is one thing: half of two orders is none.
        let order = change(&|c| c.bar.order.reverse());
        assert_eq!(Config::merge(&base, &order, &theirs).bar.order, order.bar.order);
        assert_eq!(Config::merge(&base, &base, &theirs), theirs);
        assert_eq!(Config::merge(&base, &mine, &base), mine);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4, zone: String::new() });
        c.bar.pins = Some(vec!["a".into()]);
        assert!(!Config::parse("[bar]\nall_screens = false").bar.floating_panels);
        c.bar.floating_panels = true;
        assert!(!c.bar.order.contains(&Island::ShowDesktop));
        c.bar.order.push(Island::ShowDesktop);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn an_island_can_stand_at_either_end() {
        let mut b = Config::parse("[bar]\norder = [\"cpu\", \"status\", \"pill\", \"apps\", \"disk\"]").bar;
        b.put(Island::Cpu, Stand::Start, None);
        b.put(Island::Disk, Stand::Start, Some(Island::Cpu));
        b.put(Island::Status, Stand::End, None);
        assert_eq!(b.order, [Island::Disk, Island::Cpu, Island::Pill, Island::Apps, Island::Status]);
        assert_eq!([Island::Disk, Island::Pill, Island::Status].map(|i| b.stand(i)), [Stand::Start, Stand::Middle, Stand::End]);
        let c = Config { bar: b.clone(), ..Default::default() };
        assert_eq!(Config::parse(&c.text()), c);
        b.put(Island::Disk, Stand::Middle, Some(Island::Apps));
        assert_eq!((b.order[2], b.places.len()), (Island::Disk, 2), "the middle goes without saying");
        // The button for the desktop is in the corner by itself, unless somebody wants it elsewhere.
        b.put(Island::ShowDesktop, Stand::End, None);
        assert!(b.stand(Island::ShowDesktop) == Stand::End && !b.places.contains_key(&Island::ShowDesktop));
        b.put(Island::Status, Stand::Middle, None);
        b.order.push(Island::Github);
        b.put(Island::Github, Stand::Start, None);
        b.put(Island::ShowDesktop, Stand::Middle, None);
        assert_eq!(b.stand(Island::ShowDesktop), Stand::Middle);
        // It stays there when somebody else comes after it.
        b.places.clear();
        assert_eq!(b.order.last(), Some(&Island::ShowDesktop));
        b.put(Island::Cpu, Stand::End, None);
        assert_eq!((b.order.last(), b.stand(Island::ShowDesktop)), (Some(&Island::Cpu), Stand::End));
        b.show(Island::Cpu, false);
        assert!(!b.order.contains(&Island::Cpu));
        b.show(Island::Cpu, true);
        assert_eq!((b.order.last(), b.stand(Island::Cpu)), (Some(&Island::Cpu), Stand::End), "it comes back to where it stood");
        b.edge = Edge::Left;
        b.toggle_tray_pin("a");
        b.arrange_again();
        assert!(b.places.is_empty() && b.edge == Edge::Bottom && b.order.contains(&Island::Tray));
    }
    #[test]
    fn apps_can_share_a_place() {
        let mut b = Bar::default();
        b.join("a", "b");
        let key = b.folders[0].key();
        assert_eq!((key.as_str(), b.folders[0].apps.concat()), ("folder:1", "ba".into()));
        b.join("c", &key);
        b.put_in(&key, "c", 0);
        b.join("d", "e");
        b.join("b", "folder:2");
        assert_eq!(b.folders.iter().map(|f| f.apps.concat()).collect::<Vec<_>>(), ["ca", "edb"], "each is in one of them");
        assert_eq!((b.folder_of("d").map(|f| f.id), b.folder_of("x").map(|f| f.id)), (Some(2), None));
        // Never one in another, nor one that is not there.
        b.join("folder:1", "folder:2");
        b.join("a", "a");
        b.join("a", "folder:9");
        assert_eq!(b.folders[0].apps.concat(), "ca");
        b.folders[1].name = "Räume".into();
        let c = Config { bar: b.clone(), ..Default::default() };
        assert_eq!(Config::parse(&c.text()), c);
        b.take_out("c");
        b.tidy_folders();
        assert_eq!((b.folders.len(), b.folders[0].id), (1, 2), "one alone needs no folder");
        let c = Config::parse("[[bar.folders]]\nid = 1\napps = [\"a\", \"b\"]\n[[bar.folders]]\nid = 1\napps = [\"b\", \"c\", \"folder:1\"]\n[[bar.folders]]\nid = 4");
        assert_eq!(c.bar.folders.iter().map(|f| (f.id, f.apps.concat())).collect::<Vec<_>>(), [(1, "ab".into()), (2, "c".into())]);
    }
    #[test]
    fn a_place_nobody_knows_costs_only_itself() {
        let c = Config::parse("[bar]\nedge = \"left\"\n[bar.places]\ncpu = \"start\"\nmoon = \"end\"");
        assert_eq!((c.bar.edge, c.bar.places), (Edge::Left, [(Island::Cpu, Stand::Start)].into()));
    }

    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Tray, Island::Status]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.order.rotate_left(1);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order.last(), Some(&Island::Tray));
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn the_depth_counts_from_the_edge_with_the_bar() {
        let deep = |e: Edge| e.depth((100.0, 30.0), (1920.0, 1080.0));
        assert_eq!([Edge::Bottom, Edge::Top, Edge::Left, Edge::Right].map(deep), [1050.0, 30.0, 100.0, 1820.0]);
    }
    #[test]
    fn a_dragged_tray_icon_goes_between_those_that_can_be_seen() {
        let bar = |pins: &[&str]| Bar { tray_pins: pins.iter().map(|p| p.to_string()).collect(), ..Default::default() };
        let shown = |s: &[&str]| s.iter().map(|p| p.to_string()).collect::<Vec<_>>();
        let mut b = bar(&["a", "asleep", "b", "c"]);
        b.place_tray_pin("c", &shown(&["a", "b"]), 1);
        assert_eq!(b.tray_pins, ["a", "asleep", "c", "b"]);
        b.place_tray_pin("a", &shown(&["c", "b"]), 2);
        assert_eq!(b.tray_pins, ["asleep", "c", "b", "a"]);
        b.place_tray_pin("a", &shown(&["c", "b"]), 2);
        assert_eq!(b.tray_pins, ["asleep", "c", "b", "a"], "nothing changes where it already is");
        b.place_tray_pin("new", &shown(&["c", "b", "a"]), 0);
        assert_eq!(b.tray_pins, ["asleep", "new", "c", "b", "a"]);
        // Those that did not fit stay behind the last one that did.
        let mut b = bar(&["a", "b", "beyond"]);
        b.place_tray_pin("new", &shown(&["a", "b"]), 2);
        assert_eq!(b.tray_pins, ["a", "b", "new", "beyond"]);
        // The first one brings the island with it.
        let mut b = bar(&[]);
        assert!(!b.order.contains(&Island::Tray));
        b.place_tray_pin("new", &[], 0);
        assert!(b.tray_pins == ["new"] && b.order.windows(2).any(|p| p == [Island::Tray, Island::Status]));
    }
    #[test]
    fn buttons_of_ones_own_come_with_their_island() {
        let mut c = Config::default();
        (0..20).for_each(|_| c.bar.add_button());
        assert_eq!((c.bar.buttons.len(), c.bar.order.contains(&Island::Buttons)), (crate::buttons::MOST, true));
        c.bar.move_button(1, 1);
        c.bar.move_button(12, 1);
        assert_eq!(c.bar.buttons.iter().map(|b| b.id).take(3).collect::<Vec<_>>(), [2, 1, 3]);
        c.bar.buttons[4].id = 2;
        (c.bar.buttons[0].name, c.bar.buttons[0].target) = ("a \"b\"".into(), r"C:\x".into());
        let c = Config::parse(&c.text());
        assert!(c.bar.buttons[4].id == 13 && c.bar.buttons[0].name == "a \"b\"", "each has a number of its own");
        let mut b = c.bar;
        b.buttons.iter().map(|b| b.id).collect::<Vec<_>>().into_iter().for_each(|id| b.remove_button(id));
        assert!(b.buttons.is_empty() && !b.order.contains(&Island::Buttons));
    }
    #[test]
    fn languages_round_trip() {
        for lang in ["auto", "en", "pl", "ru"] {
            let c = Config::parse(&format!("[general]\nlanguage = \"{lang}\"\n"));
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
            assert_eq!(c.general.language, lang);
        }
        assert_eq!(Config::parse("[general]\nlanguage = \"unknown\"\n").general.language, "auto");
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_slip_is_noticed() {
        assert!(!Config::understood("[look\ntint = 0.5") && Config::understood("[look]\ntint = 0.5") && Config::understood(""));
        assert_eq!(Config::parse("[look\ntint = 0.5"), Config::default());
        assert_eq!(Config::parse(&Config::default().text()), Config::default());
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
    #[test]
    fn a_game_can_be_typed_the_way_people_write_it() {
        for typed in ["cyberpunk2077", "Cyberpunk 2077", "CYBERPUNK2077.EXE"] {
            let mut g = Games { step_aside: true, exes: vec![] };
            assert!(g.add(typed), "{typed}");
            assert!(g.has(r"C:\Games\Cyberpunk2077.exe") && !g.has(r"C:\Games\Cyberpunk.exe"), "{typed}: {:?}", g.exes);
            assert!(!g.add("cyberpunk2077") && !g.add("cyberpunk2077.exe") && !g.add("Cyberpunk 2077"), "{typed} is there already");
        }
        // One that was added before names were completed.
        assert!(Games { step_aside: true, exes: vec!["minecraft".into()] }.has(r"C:\x\Minecraft.exe"));
        // With its folder it is that file and no other.
        let mut g = Games { step_aside: true, exes: vec![] };
        g.add(r"C:\My Games\one.exe");
        assert!(g.has(r"c:\my games\ONE.exe") && !g.has(r"C:\MyGames\one.exe"));
    }
    #[test]
    fn lists_changed_in_two_places_keep_both_changes() {
        let mut base = Config::default();
        base.games.exes = vec!["old.exe".into(), "gone.exe".into()];
        let (mut mine, mut theirs) = (base.clone(), base.clone());
        mine.games.add("one.exe");
        theirs.games.exes = vec!["old.exe".into(), "two.exe".into()];
        assert_eq!(Config::merge(&base, &mine, &theirs).games.exes, ["old.exe", "one.exe", "two.exe"]);
        // Only one of them has changed it.
        assert_eq!(Config::merge(&base, &base, &theirs).games.exes, theirs.games.exes);
        assert_eq!(Config::merge(&base, &mine, &base).games.exes, mine.games.exes);
        // An order is kept too.
        mine.bar.order.reverse();
        assert_eq!(Config::merge(&base, &mine, &theirs).bar.order, mine.bar.order);
    }
    #[test]
    fn says_what_it_could_not_read() {
        let mut now = Config::default();
        now.general.name = "Ada".into();
        now.feeds.calendars = vec!["https://x/a.ics".into()];
        let (c, lost) = Config::read("[look]\ntheme = \"sepia\"\ntint = 0.4\n[home]\nfocus_minutes = \"45\"\n[games]\nlater = 1", &now);
        assert_eq!(lost, ["look.theme", "home.focus_minutes"], "what a later version may know is no mistake");
        assert_eq!((c.look.tint, c.general.name.as_str(), c.feeds.calendars.len()), (0.4, "Ada", 1), "parts that are not in it stay");
        let (c, lost) = Config::read(&now.text(), &Config::default());
        assert_eq!((c, lost.len()), (now, 0));
        assert_eq!(Config::read("look = 5", &Config::default()).1, ["look"]);
    }
}
