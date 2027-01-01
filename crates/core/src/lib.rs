//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod banner;
pub mod bubble;
pub mod buttons;
pub mod calc;
pub mod cities;
pub mod clean;
pub mod codes;
pub mod config;
pub mod date;
pub mod debloat;
pub mod devices;
pub mod edit;
pub mod everything;
pub mod feeds;
pub mod files;
pub mod i18n;
pub mod ics;
pub mod jotted;
pub mod layout;
pub mod layouts;
pub mod looks;
pub mod markup;
pub mod meet;
pub mod parcel;
pub mod profiles;
pub mod quickadd;
pub mod release;
pub mod removal;
pub mod rich;
pub mod search;
pub mod snap;
pub mod startup;
pub mod stash;
pub mod stickies;
pub mod store;
pub mod tasks;
pub mod through;
pub mod toast;
pub mod tray_menu;
pub mod undo;
pub mod usage;
pub mod written;

pub use smooth_shapes::{color, geom, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Smooth";
