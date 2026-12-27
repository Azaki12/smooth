//! What is kept from one run to the next. The labels are those of the plain files versions before 0.7 had.
use smooth_core::config::Config;
use smooth_platform::{taskbar, vault};
use std::io::Result;

pub const SETTINGS: &str = "config.toml";
pub const TODOS: &str = "todos.json";
pub const EVENTS: &str = "events.json";
pub const STASH: &str = "stash.json";
pub const SCREEN: &str = "screen.json";
pub const UPDATE: &str = "update.json";
/// There only while one copy hands over to the next.
pub const TIMER: &str = "timer.json";
/// The last limits Claude Code reported.
pub const CLAUDE: &str = "claude.json";
/// The status line of Claude Code before Smooth, and all its settings.
pub const CLAUDE_LINE: &str = "claude-line.txt";
pub const CLAUDE_BEFORE: &str = "claude-before";
/// The last copies of the calendars, by address.
pub const FEEDS: &str = "feeds";
pub const CRASH: &str = "crash.txt";

/// What somebody would miss. The rest can be fetched again or is of no use to anybody.
pub const MISSED: [&str; 8] = [SETTINGS, TODOS, EVENTS, STASH, SCREEN, UPDATE, CLAUDE_LINE, taskbar::NOTE];

pub fn settings() -> Result<Config> {
    let Some(t) = vault::own().text(SETTINGS)? else { return Ok(Config::default()) };
    if !Config::understood(&t) {
        vault::own().set_aside(SETTINGS);
    }
    Ok(Config::parse(&t))
}
pub fn save_settings(c: &Config) -> Result<()> {
    vault::own().write(SETTINGS, c.text().as_bytes())
}
/// Smooth is removed and the rest stays: what nobody would miss goes.
pub fn forget() {
    for l in [CLAUDE, CRASH, UPDATE, TIMER, FEEDS, CLAUDE_LINE, CLAUDE_BEFORE] {
        vault::own().remove(l);
    }
}
/// A program that is ending badly writes down why. Whatever it was doing may hold on to what is needed for that, so it does not
/// wait for long.
pub fn crashed(text: String) {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().spawn(move || {
        let _ = vault::own().write(CRASH, text.as_bytes());
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
}
