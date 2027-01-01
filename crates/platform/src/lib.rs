//! Everything the shell asks of Windows, one module per feature.
//!
//! Slow or blocking calls run on worker threads and report back through a `Post` closure.
//! Nothing here knows about the interface.
pub mod agents;
pub mod apps;
pub mod audio;
pub mod banners;
pub mod calls;
pub mod clipboard;
pub mod debloat;
pub mod desktops;
pub mod everything;
pub mod files;
pub mod gpu;
pub mod hello;
pub mod helper;
pub mod icons;
pub mod image;
pub mod keys;
pub mod media;
pub mod net;
pub mod notify;
pub mod ocr;
pub mod power;
pub mod privacy;
pub mod services;
pub mod sign;
pub mod sound;
pub mod sqlite;
pub mod startup;
pub mod stats;
pub mod taskbar;
pub mod tray;
pub mod util;
pub mod vault;
pub mod wallpaper;
pub mod web;
pub mod wins;
pub mod zone;

use std::sync::Arc;

/// How long to wait before asking again a service of Windows that has not started yet.
pub(crate) const LATE: std::time::Duration = std::time::Duration::from_secs(5);

/// How a worker thread reports back.
pub type Post<T> = Arc<dyn Fn(T) + Send + Sync>;

pub use windows::core::{Error, Result};
