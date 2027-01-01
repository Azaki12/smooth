#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod acts;
mod app;
mod clips;
mod debloat;
mod deeds;
mod desk;
mod drop;
mod guard;
mod icons;
mod input;
mod install;
mod jobs;
mod kept;
mod layout;
mod notes;
mod overlay;
mod pick;
mod pictures;
mod reading;
mod render;
mod search;
mod sheet;
mod spaces;
mod startup;
mod state;
mod surface;
mod take;
mod ui;
mod uia;
mod update;
mod views;
mod win;

use smooth_platform::{banners, taskbar, util, vault};
use std::time::{Duration, Instant};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::UI::HiDpi::*;

const HELP: &str = "smooth [option]
  (nothing)     start, or open the settings of the running copy
  --manager     the window to manage it from, also while it is not running
  --widget      the small widget
  --clock       the floating clock
  --clipboard   what was copied, floating
  --battery     the floating battery
  --notes       the sticky notes
  --try         start beside the Windows taskbar: nothing is hidden, no keys are taken
  --quit        end the running copy
  --restore     bring the Windows taskbar back, and end Smooth
  --install     copy to your programs, with a shortcut
  --uninstall   remove that copy
  --export <file>   write the settings to a file you can read
  --import <file>   take the settings from such a file, while Smooth is not running
  --crash       say why it ended by itself the last time
  --version";

/// How long to wait for Explorer where there is nothing else to do.
const PATIENCE: Duration = Duration::from_secs(2);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map_or("", |s| s.as_str());
    let first = arg(0);
    // The first only draws into the file it is told, the other runs the line of the user where Claude runs it.
    let path = if matches!(first, "--render" | "--claude-statusline") { arg(1).into() } else { leave_folder(arg(1)) };
    if let Some(code) = smooth_platform::helper::serve(&args) {
        // This copy runs as administrator. It does that one thing, and nothing of the rest is even looked at.
        std::process::exit(code);
    }
    if matches!(first, "--render" | "--help" | "-h" | "/?" | "--version" | "--export" | "--import" | "--crash" | "--quit") {
        // A program without a console can still write to the one it was started from.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    let end = |r: windows::core::Result<()>| {
        if let Err(e) = r {
            install::failed(&e);
            std::process::exit(1);
        }
    };
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    smooth_core::i18n::set_language(util::system_look().language);
    match first {
        "" | "--try" => run(first == "--try"),
        "--widget" => desk(win::Role::Widget, arg(1).parse().unwrap_or(0)),
        "--clock" => desk(win::Role::Clock, 0),
        "--battery" => desk(win::Role::Battery, 0),
        "--clipboard" => desk(win::Role::Board, arg(1).parse().unwrap_or(0)),
        "--notes" => desk(win::Role::Notes, arg(1).parse().unwrap_or(0)),
        // Only the bar and the other notes know their numbers.
        "--note" => arg(1).parse().map(|id| desk(win::Role::Slip(id), 0)).unwrap_or_default(),
        "--manager" => desk(win::Role::Manager, arg(1).parse().unwrap_or(0)),
        "--render" => {
            if let Err(e) = render::run(&args[1..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "--guard" => std::process::exit(guard::detach(arg(1).parse().unwrap_or(0), arg(2) == guard::TRIAL) as i32),
        "--watch" => guard::watch(arg(1).parse().unwrap_or(0), arg(2) == guard::TRIAL),
        "--handover" => update::hand_over(arg(1).parse().unwrap_or(0), arg(2), &args[3.min(args.len())..]),
        "--restore" => {
            // A copy that goes on would hide it again.
            if let Err(e) = deeds::taskbar_back() {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "--export" | "--import" => {
            if let Err(e) = exchange(first == "--export", &path) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "--crash" => println!("{}", vault::own().text(kept::CRASH).ok().flatten().unwrap_or("It never did.".into())),
        "--quit" => {
            // Come back only when it is gone, so that whatever follows can start a new one.
            if let Some(pid) = win::call(win::Role::Shell, win::Call::Quit) {
                guard::ended(pid, Duration::from_secs(10));
            }
            if win::shell().is_some() {
                eprintln!("Smooth is still running");
                std::process::exit(1);
            }
        }
        "--install" => end(install::install()),
        "--uninstall" => end(install::uninstall()),
        pick::FLAG => pick::serve(&args[1..]),
        "--claude-statusline" => install::claude_line(),
        "--version" => println!("{} {}", smooth_core::APP, env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "/?" => println!("{HELP}"),
        other => {
            eprintln!("unknown option: {other}\n{HELP}");
            std::process::exit(2);
        }
    }
}

/// Go to the folder of Windows, and give back `path` and what else names a place as seen from here.
fn leave_folder(path: &str) -> String {
    let whole = |p: &std::ffi::OsStr| std::path::absolute(p).unwrap_or_else(|_| p.into());
    if let Some(home) = std::env::var_os("SMOOTH_HOME").filter(|h| !h.is_empty()) {
        // There is no other thread yet.
        unsafe { std::env::set_var("SMOOTH_HOME", whole(&home)) };
    }
    let path = if path.is_empty() { String::new() } else { whole(path.as_ref()).to_string_lossy().into_owned() };
    util::leave_folder();
    path
}

/// The settings as a file of the user, there and back.
fn exchange(out: bool, path: &str) -> std::io::Result<()> {
    let wrong = |m: &str| Err(std::io::Error::other(m.to_string()));
    if path.is_empty() {
        return wrong("which file?");
    }
    if out {
        return std::fs::write(path, kept::settings()?.text());
    }
    if guard::running() {
        return wrong("Smooth is running and would write its own settings over these. End it first: smooth --quit");
    }
    // Read first: nothing is written over what nobody could read.
    let now = kept::settings()?;
    let (new, lost) = deeds::restore(std::path::Path::new(path), &now).map_err(std::io::Error::other)?;
    kept::save_settings(&new)?;
    if !lost.is_empty() {
        eprintln!("left out, because nobody can make sense of it: {}", lost.join(", "));
    }
    win::call_others(win::Call::Reload);
    Ok(())
}

/// Whoever ends badly writes down why.
fn report() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let text = format!("{} {}\n{p}\n{}\n", smooth_core::APP, env!("CARGO_PKG_VERSION"), std::backtrace::Backtrace::force_capture());
        kept::crashed(text);
        before(p);
    }));
}

/// The window to manage Smooth from. A second one only brings the first to the front, with that page.
fn desk(role: win::Role, page: usize) {
    let since = Instant::now();
    while !guard::alone(role) {
        match win::tell(role, win::Call::Show, page) {
            // It may be about to end.
            Some(pid) if !guard::ended(pid, Duration::from_millis(1500)) => return,
            _ if since.elapsed() > Duration::from_secs(8) => return,
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    report();
    match app::start(app::Run { hands_off: install::checking(), role, ..Default::default() }, page) {
        Ok(true) => drop(deeds::spawn(&role.flag())),
        Ok(false) => {}
        Err(e) => {
            install::failed(&e);
            std::process::exit(1);
        }
    }
}

fn run(trial: bool) {
    let trial = trial || install::checking();
    let since = Instant::now();
    while !guard::alone(win::Role::Shell) {
        // The other copy may be about to end. Then this one takes its place.
        match win::call(win::Role::Shell, win::Call::Show) {
            Some(pid) if !guard::ended(pid, Duration::from_millis(1500)) => return,
            _ if since.elapsed() > Duration::from_secs(5) => return,
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let var = |k: &str| std::env::var(k).ok();
    let screens = var("SMOOTH_SCREEN").map_or(0, |s| s.split(',').filter_map(|n| n.trim().parse::<u32>().ok()).filter(|n| *n < 32).fold(0, |bits, n| bits | 1 << n));
    let how = app::Run { trial, hands_off: install::checking(), screens, role: win::Role::Shell };
    // A copy that did not end properly may have left the taskbar hidden, and then a trial beside it makes no sense either.
    taskbar::give_back(PATIENCE);
    guard::start(trial);
    report();
    match std::panic::catch_unwind(|| app::start(how, 0)) {
        Ok(Ok(again)) => {
            if again {
                // It waits until this one is gone.
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).args(trial.then_some("--try")).spawn();
                }
            }
        }
        Ok(Err(e)) => {
            banners::show();
            taskbar::give_back(PATIENCE);
            install::failed(&e);
            std::process::exit(1);
        }
        Err(_) => {
            banners::show();
            taskbar::give_back(PATIENCE);
            std::process::exit(guard::PANIC as i32);
        }
    }
}
