//! Windows and their messages. A window procedure only writes down what happened; the program
//! reads it later, so nothing is ever called back in the middle of something else.
use smooth_platform::util::{hwnd, id};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::Ime::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ime {
    /// Text being composed inline, with the caret offset in characters.
    Preedit(String, usize),
    /// Final composed text to insert into the active field.
    Commit(String),
    /// The input method finished or cancelled composition.
    End,
}

/// What happened, in the order it happened. The first number is the window, points are desktop pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Move(isize, i32, i32),
    Leave(isize),
    Press(isize, Button, i32, i32),
    Release(isize, Button, i32, i32),
    /// The mouse was taken away in the middle of a drag.
    Lost,
    Wheel(isize, i32, i32, i32),
    Key(u16),
    Char(char),
    Ime(Ime),
    Active(isize, bool),
    /// The shell hook: code and window.
    Shell(u32, isize),
    Clipboard,
    Settings(u32),
    Display,
    /// Woke up from sleep.
    Resumed,
    /// The screen went on or off, or the session was locked or unlocked.
    Visible(bool),
    Power,
    Explorer,
    /// Explorer reported that appbar positions changed (`ABN_POSCHANGED`).
    Strip,
    /// The session ends; keep what must be kept.
    Ending,
    /// Another instance was started with this request, or one in another role has something to say. The number says more about it.
    Call(Call, usize),
    /// A window of the ordinary kind has another size or place.
    Sized(isize),
    /// Its cross was clicked.
    Close(isize),
    /// Something is dragged over a window; `None` when it leaves. Whether we can keep it: files and text.
    Drag(isize, Option<(i32, i32)>, bool),
    Drop(isize, Vec<String>, Option<String>),
    /// A screen reader or another tool wants something from the place with this number.
    /// Which place, and what was there when it was looked at.
    Ask(isize, usize, (crate::state::Act, String), crate::uia::Ask),
}

/// What this copy is: the same program can be the bar, the window to manage it from, the small widget, the floating clock, the floating
/// clipboard, the sticky notes, or the floating battery. Each is there once, and so is each note that has a window of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    Shell,
    Manager,
    Widget,
    Clock,
    Board,
    Notes,
    Battery,
    /// One note, by its number.
    Slip(u32),
}
impl Role {
    /// All but the single notes.
    pub const ALL: [Role; 7] = [Role::Shell, Role::Manager, Role::Widget, Role::Clock, Role::Board, Role::Notes, Role::Battery];
    /// They come with the bar and go with it, as the settings say.
    pub const COMPANIONS: [Role; 4] = [Role::Clock, Role::Board, Role::Notes, Role::Battery];
    /// The class of the window that hears for it, which is how the others find it.
    fn host(self) -> PCWSTR {
        match self {
            Role::Shell => w!("SmoothShellHost"),
            Role::Manager => w!("SmoothShellManager"),
            Role::Widget => w!("SmoothShellWidget"),
            Role::Clock => w!("SmoothShellClock"),
            Role::Board => w!("SmoothShellBoard"),
            Role::Notes => w!("SmoothShellNotes"),
            Role::Battery => w!("SmoothShellBattery"),
            Role::Slip(_) => w!("SmoothShellSlip"),
        }
    }
    /// It stands next to the bar, or in for it, and leaves the taskbar and the keys alone.
    pub fn desk(self) -> bool {
        self != Role::Shell
    }
    /// A small thing on the desktop that hangs from its upper right corner and can be dragged.
    pub fn floats(self) -> bool {
        matches!(self, Role::Widget | Role::Clock | Role::Board | Role::Notes | Role::Battery | Role::Slip(_))
    }
    /// It has something to write in, and has the keyboard only for that.
    pub fn writes(self) -> bool {
        self.folds() || self.notes()
    }
    /// What came with the bar and gives the keyboard back to whoever had it.
    pub fn borrows(self) -> bool {
        self == Role::Board || self.notes()
    }
    pub fn notes(self) -> bool {
        matches!(self, Role::Notes | Role::Slip(_))
    }
    /// It comes with the bar and goes with it.
    pub fn follows(self) -> bool {
        Role::COMPANIONS.contains(&self) || self.notes()
    }
    /// It can be folded into a small island.
    pub fn folds(self) -> bool {
        matches!(self, Role::Widget | Role::Board | Role::Notes)
    }
    pub fn wanted(self, c: &smooth_core::config::Config) -> bool {
        match self {
            Role::Clock => c.clock.show,
            Role::Board => c.board.show,
            Role::Notes => c.stickies.show,
            Role::Battery => c.battery.show,
            _ => true,
        }
    }
    /// How the program is started to be that.
    pub fn flag(self) -> Vec<String> {
        let one = |s: &str| vec![s.to_string()];
        match self {
            Role::Shell => vec![],
            Role::Manager => one("--manager"),
            Role::Widget => one("--widget"),
            Role::Clock => one("--clock"),
            Role::Board => one("--clipboard"),
            Role::Notes => one("--notes"),
            Role::Battery => one("--battery"),
            Role::Slip(id) => vec!["--note".into(), id.to_string()],
        }
    }
}

/// What one copy can ask of another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Show = 1,
    Quit = 2,
    /// The settings on the disk have changed, or the lists.
    Reload = 3,
    /// End, and start again.
    Restart = 4,
    /// Show the tray icons.
    Tray = 5,
    ClearClips = 6,
    ClearLists = 7,
    ClearScreen = 8,
    ClearAll = 9,
    /// Let the islands be arranged.
    Customize = 10,
    /// To the floating clipboard: the list on the disk has changed.
    Clips = 11,
    /// From there, because the list belongs to the bar. The number says which one: twice its own, and one more if it is to be kept.
    PinClip = 12,
    /// Its number, or 0 for all that are not kept.
    DropClip = 13,
    /// Its number, and what to do with that picture: see `clips::Use`.
    UseClip = 14,
    /// To the floating clipboard: how it went to read the words in a picture. See `clips::Reading`.
    WordsRead = 15,
    /// To whoever has something to do with them: the sticky notes on the disk have changed.
    Notes = 16,
    /// To the sticky notes: show this one, or begin a new one. See `notes::Wish`.
    NoteShow = 17,
    /// To what floats: back to where it began.
    Gather = 18,
}
impl Call {
    /// Whether this can be from another copy. Whoever shows the icons of other programs sends a click on one to the window that program names, with its
    /// message and its number, and the click itself is the second value: that of a button, `NIN_SELECT` or `WM_CONTEXTMENU`. So nothing that ends a
    /// copy or deletes something is done with such a value. What copies send there is 0, 1, a version, or a number far longer than a click has.
    fn meant(self, more: usize) -> bool {
        let last = more as u16 as u32;
        let click = (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&last) || (WM_USER..WM_USER + 16).contains(&last) || last == WM_CONTEXTMENU;
        let short = more <= u32::MAX as usize || more as isize as i32 as isize == more as isize;
        !(click && short) || !matches!(self, Call::Quit | Call::Restart | Call::ClearClips | Call::ClearLists | Call::ClearScreen | Call::ClearAll)
    }
    pub const ALL: [Call; 18] = [
        Call::Show,
        Call::Quit,
        Call::Reload,
        Call::Restart,
        Call::Tray,
        Call::ClearClips,
        Call::ClearLists,
        Call::ClearScreen,
        Call::ClearAll,
        Call::Customize,
        Call::Clips,
        Call::PinClip,
        Call::DropClip,
        Call::UseClip,
        Call::WordsRead,
        Call::Notes,
        Call::NoteShow,
        Call::Gather,
    ];
    fn of(n: usize) -> Call {
        Self::ALL.into_iter().find(|c| *c as usize == n).unwrap_or(Call::Show)
    }
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static CURSOR: Cell<Cursor> = const { Cell::new(Cursor::Arrow) };
    static HIGH: Cell<u16> = const { Cell::new(0) };
    static CALLED: Cell<bool> = const { Cell::new(false) };
    static WATCHED: Cell<isize> = const { Cell::new(0) };
    /// `None` for a copy that only does something and ends.
    static ROLE: Cell<Option<Role>> = const { Cell::new(None) };
    static IDS: Cell<[u32; 4]> = const { Cell::new([0; 4]) };
    static HOST: Cell<isize> = const { Cell::new(0) };
    /// The least size of the ordinary window, with its frame.
    static LEAST: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    /// It is being resized, and by whom it is painted then.
    static SIZING: Cell<bool> = const { Cell::new(false) };
    static LIVE: Cell<Option<Live>> = const { Cell::new(None) };
}
/// While an edge is being dragged, Windows has a loop of its own and ours stands still. This is how something is painted anyway.
pub type Live = (*mut std::ffi::c_void, unsafe fn(*mut std::ffi::c_void));
/// Hand a message to its window. `live` may be called in the middle of it, so nobody else touches what it points to until then.
pub fn dispatch(m: &MSG, live: Live) {
    LIVE.set(Some(live));
    unsafe { DispatchMessageW(m) };
    LIVE.set(None);
}

pub const WAKE: u32 = WM_APP + 1;
/// Callback of the reserved strips.
pub const STRIP: u32 = WM_APP + 2;

pub fn push(e: Ev) {
    QUEUE.with_borrow_mut(|q| {
        if let (Ev::Move(a, ..), Some(Ev::Move(b, ..))) = (&e, q.back()) {
            if a == b {
                q.pop_back();
            }
        }
        if !(matches!(e, Ev::Sized(_)) && q.back() == Some(&e)) {
            q.push_back(e);
        }
    });
    // Many messages are sent, not posted, and `GetMessageW` handles those without returning. A
    // posted one makes it return, so that the event is not left until something else happens.
    if !CALLED.replace(true) {
        unsafe {
            let _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn next() -> Option<Ev> {
    let e = QUEUE.with_borrow_mut(|q| q.pop_front());
    if e.is_none() {
        CALLED.set(false);
    }
    e
}
/// What the pointer looks like over ours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Arrow,
    Text,
    /// Over an edge that can be pulled: sideways, up and down, or both at the lower left corner.
    Wide,
    Tall,
    Corner,
}
impl Cursor {
    fn show(self) {
        let name = match self {
            Cursor::Arrow => IDC_ARROW,
            Cursor::Text => IDC_IBEAM,
            Cursor::Wide => IDC_SIZEWE,
            Cursor::Tall => IDC_SIZENS,
            Cursor::Corner => IDC_SIZENESW,
        };
        unsafe {
            if let Ok(c) = LoadCursorW(None, name) {
                SetCursor(Some(c));
            }
        }
    }
}
pub fn cursor(now: Cursor) {
    if CURSOR.replace(now) != now {
        now.show();
    }
}

fn call_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("SmoothShellCall")) }
}
/// The only request a program with fewer rights may make: it shows something and changes nothing.
fn show_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("SmoothShellShow")) }
}
/// Under this name the window of a copy keeps the number of the last request it has carried out.
const DONE: PCWSTR = w!("Done");

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let me = id(h);
        let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        let screen = |x: i32, y: i32| {
            let mut p = POINT { x, y };
            let _ = ClientToScreen(h, &mut p);
            (p.x, p.y)
        };
        let [shell, explorer, call, show] = IDS.get();
        match m {
            WM_MOUSEMOVE => {
                if WATCHED.replace(me) != me {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
                let (sx, sy) = screen(x, y);
                push(Ev::Move(me, sx, sy));
            }
            // WM_MOUSELEAVE
            0x02A3 => {
                WATCHED.set(0);
                push(Ev::Leave(me));
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let (sx, sy) = screen(x, y);
                push(Ev::Press(me, Button::Left, sx, sy));
            }
            WM_RBUTTONDOWN => {
                let (sx, sy) = screen(x, y);
                push(Ev::Press(me, Button::Right, sx, sy));
            }
            WM_MBUTTONDOWN => {
                let (sx, sy) = screen(x, y);
                push(Ev::Press(me, Button::Middle, sx, sy));
            }
            WM_LBUTTONUP => {
                let (sx, sy) = screen(x, y);
                push(Ev::Release(me, Button::Left, sx, sy));
            }
            WM_RBUTTONUP => {
                let (sx, sy) = screen(x, y);
                push(Ev::Release(me, Button::Right, sx, sy));
            }
            WM_MBUTTONUP => {
                let (sx, sy) = screen(x, y);
                push(Ev::Release(me, Button::Middle, sx, sy));
            }
            WM_CAPTURECHANGED => push(Ev::Lost),
            WM_MOUSEWHEEL => {
                push(Ev::Wheel(me, (w.0 >> 16) as i16 as i32, x, y));
            }
            WM_SETCURSOR => {
                CURSOR.get().show();
                return LRESULT(1);
            }
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                // Keys consumed by an input method arrive as VK_PROCESSKEY; do not fire shell shortcuts for them.
                if w.0 as u16 != VK_PROCESSKEY.0 {
                    push(Ev::Key(w.0 as u16));
                }
                // Alt+F4 must reach nobody, F10 must not open a menu.
                if m == WM_KEYDOWN {
                    return LRESULT(0);
                }
            }
            WM_SYSCOMMAND | WM_CLOSE => return LRESULT(0),
            WM_IME_SETCONTEXT => {
                // We draw the composition string inline; keep only the candidate list window.
                let flags = l.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize);
                return DefWindowProcW(h, m, w, LPARAM(flags));
            }
            WM_IME_STARTCOMPOSITION => {}
            WM_IME_COMPOSITION => {
                let flags = l.0 as u32;
                let c = ImmGetContext(h);
                if !c.is_invalid() {
                    if flags & GCS_RESULTSTR.0 != 0 {
                        if let Some(s) = ime_string(c, GCS_RESULTSTR) {
                            push(Ev::Ime(Ime::Commit(s)));
                        }
                    }
                    if flags & GCS_COMPSTR.0 != 0 {
                        if let Some(s) = ime_string(c, GCS_COMPSTR) {
                            let cur = ime_cursor(c, &s);
                            push(Ev::Ime(Ime::Preedit(s, cur)));
                        }
                    } else if flags == 0 {
                        push(Ev::Ime(Ime::Preedit(String::new(), 0)));
                    }
                    let _ = ImmReleaseContext(h, c);
                }
            }
            WM_IME_ENDCOMPOSITION => push(Ev::Ime(Ime::End)),
            WM_CHAR => {
                let u = w.0 as u16;
                if (0xD800..0xDC00).contains(&u) {
                    HIGH.set(u);
                } else {
                    let pair = [HIGH.take(), u];
                    let s = if (0xDC00..0xE000).contains(&u) { &pair[..] } else { &pair[1..] };
                    if let Some(Ok(c)) = char::decode_utf16(s.iter().copied()).next() {
                        push(Ev::Char(c));
                    }
                }
            }
            WM_ACTIVATE => {
                push(Ev::Active(me, w.0 & 0xffff != WA_INACTIVE as usize));
                // This is what gives the window the keyboard.
                return DefWindowProcW(h, m, w, l);
            }
            WM_CLIPBOARDUPDATE => push(Ev::Clipboard),
            WM_SETTINGCHANGE => push(Ev::Settings(w.0 as u32)),
            WM_DISPLAYCHANGE | WM_DPICHANGED => push(Ev::Display),
            WM_POWERBROADCAST => match w.0 as u32 {
                PBT_APMRESUMEAUTOMATIC => push(Ev::Resumed),
                PBT_POWERSETTINGCHANGE => {
                    let s = &*(l.0 as *const POWERBROADCAST_SETTING);
                    if s.PowerSetting == windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE {
                        push(Ev::Visible(s.Data[0] != 0));
                    }
                }
                _ => push(Ev::Power),
            },
            WM_WTSSESSION_CHANGE => match w.0 as u32 {
                WTS_SESSION_LOCK => push(Ev::Visible(false)),
                WTS_SESSION_UNLOCK => push(Ev::Visible(true)),
                _ => {}
            },
            WM_QUERYENDSESSION => {
                push(Ev::Ending);
                return LRESULT(1);
            }
            WM_ENDSESSION if w.0 != 0 && ROLE.get() == Some(Role::Shell) => smooth_platform::taskbar::give_back(std::time::Duration::from_secs(2)),
            WM_GETOBJECT => {
                if let Some(r) = crate::uia::answer(h, w, l) {
                    return r;
                }
                return DefWindowProcW(h, m, w, l);
            }
            // ABN_POSCHANGED (1): Explorer recalculated the work area; check our strip.
            // ABN_FULLSCREENAPP (2) and friends: look at the windows again.
            STRIP if w.0 == 1 => push(Ev::Strip),
            STRIP => push(Ev::Shell(4, 0)),
            _ if m == shell && shell != 0 => push(Ev::Shell(w.0 as u32, l.0)),
            _ if m == explorer && explorer != 0 => push(Ev::Explorer),
            _ if m == call && call != 0 => {
                if Call::of(w.0).meant(l.0 as usize) {
                    push(Ev::Call(Call::of(w.0), l.0 as usize));
                }
            }
            _ if m == show && show != 0 => push(Ev::Call(Call::Show, l.0 as usize)),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

/// The procedure of the ordinary window: Windows looks after its frame.
unsafe extern "system" fn frame(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_CLOSE => push(Ev::Close(id(h))),
            // Alt alone would wait for a menu there is not.
            WM_SYSCOMMAND if w.0 as u32 & 0xfff0 == SC_KEYMENU && l.0 == 0 => {}
            WM_SETCURSOR if l.0 as u32 & 0xffff == HTCLIENT => return proc(h, m, w, l),
            WM_SYSCOMMAND | WM_MOUSEACTIVATE | WM_SETCURSOR | WM_SYSKEYDOWN => return DefWindowProcW(h, m, w, l),
            WM_ERASEBKGND => return LRESULT(1),
            WM_GETMINMAXINFO => {
                let i = &mut *(l.0 as *mut MINMAXINFO);
                (i.ptMinTrackSize.x, i.ptMinTrackSize.y) = LEAST.get();
            }
            WM_DPICHANGED => {
                let r = *(l.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                push(Ev::Sized(id(h)));
            }
            WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE => SIZING.set(m == WM_ENTERSIZEMOVE),
            WM_SIZE | WM_MOVE if !IsIconic(h).as_bool() => {
                push(Ev::Sized(id(h)));
                if SIZING.get() {
                    // Taken out for as long as it is busy: it may cause such a message itself.
                    if let Some((app, f)) = LIVE.take() {
                        f(app);
                        LIVE.set(Some((app, f)));
                    }
                }
            }
            WM_SIZE | WM_MOVE => {}
            _ => return proc(h, m, w, l),
        }
        LRESULT(0)
    }
}

pub const CLASS: PCWSTR = w!("SmoothShell");
const FRAME: PCWSTR = w!("SmoothShellWindow");

pub fn register(role: Role) -> Result<()> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        ROLE.set(Some(role));
        IDS.set([RegisterWindowMessageW(w!("SHELLHOOK")), RegisterWindowMessageW(w!("TaskbarCreated")), call_message(), show_message()]);
        for name in [CLASS, role.host()] {
            let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: name, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            if RegisterClassW(&wc) == 0 {
                return Err(Error::from_thread());
            }
        }
        if role == Role::Manager {
            // The first icon of the program.
            let icon = LoadIconW(Some(hi.into()), PCWSTR(1 as _)).unwrap_or_default();
            let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(frame), hInstance: hi.into(), lpszClassName: FRAME, hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: icon, ..Default::default() };
            if RegisterClassW(&wc) == 0 {
                return Err(Error::from_thread());
            }
        }
        Ok(())
    }
}

/// Instances with different data are different programs, and so are single notes.
fn home(role: Role) -> HSTRING {
    let dir = smooth_platform::util::data_dir();
    match role {
        // No folder has such a name.
        Role::Slip(id) => format!("{}|{id}", dir.display()).into(),
        _ => dir.as_os_str().into(),
    }
}
/// The single notes that have a window right now.
pub fn slips() -> Vec<Role> {
    let (mut v, mut last, all) = (vec![], None, home(Role::Slip(0)).to_string());
    let all = all.trim_end_matches('0');
    unsafe {
        while let Ok(h) = FindWindowExW(None, last, Role::Slip(0).host(), None) {
            let mut b = [0u16; 600];
            let n = GetWindowTextW(h, &mut b).max(0) as usize;
            v.extend(String::from_utf16_lossy(&b[..n]).strip_prefix(all).and_then(|id| id.parse().ok()).map(Role::Slip));
            last = Some(h);
        }
    }
    v
}
/// The window that hears about the system. Never shown.
pub fn host(role: Role) -> Result<isize> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, role.host(), &home(role), WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None)?;
        HOST.set(id(h));
        // Another instance may run without our rights. It may only have something shown: whatever else can be asked for ends this
        // copy or deletes something, and every program in a sandbox could ask for it.
        let _ = ChangeWindowMessageFilterEx(h, show_message(), MSGFLT_ALLOW, None);
        if role.notes() {
            // What is locked is hidden again when nobody is there.
            let _ = WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION);
        }
        if role.desk() {
            return Ok(id(h));
        }
        let _ = RegisterShellHookWindow(h);
        let _ = RegisterPowerSettingNotification(h.into(), &windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
        let _ = WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION);
        smooth_platform::clipboard::watch(id(h));
        Ok(id(h))
    }
}

/// A pair of windows for one screen: one covering it that shows things and lets every click through,
/// and one invisible window sized tightly to its active region so fullscreen detectors (such as live
/// wallpaper engines and Windows itself) do not mistake a focused panel for a fullscreen app.
pub fn pair(x: i32, y: i32, w: i32, h: i32) -> Result<(isize, isize)> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let common = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let show = CreateWindowExW(common | WS_EX_TRANSPARENT | WS_EX_LAYERED, CLASS, w!(""), WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None)?;
        let _ = SetLayeredWindowAttributes(show, COLORREF(0), 255, LWA_ALPHA);
        let input = CreateWindowExW(common, CLASS, &HSTRING::from(smooth_core::APP), WS_POPUP, x, y, 1, 1, None, None, Some(hi.into()), None).inspect_err(|_| destroy(id(show)))?;
        SetWindowRgn(input, Some(CreateRectRgn(0, 0, 0, 0)), false);
        for h in [show, input] {
            // They cover the whole screen, but are not a program in full screen. Without this mark Windows takes them for one,
            // turns on "do not disturb" by itself, and notifications arrive without a sound.
            let _ = SetPropW(h, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
            let on = BOOL(1);
            use windows::Win32::Graphics::Dwm::*;
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
            // Neither shows up in Win+Tab, and "show desktop" leaves them alone.
            let _ = DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
        }
        Ok((id(show), id(input)))
    }
}
const ORDINARY: (WINDOW_EX_STYLE, WINDOW_STYLE) = (WS_EX_NOREDIRECTIONBITMAP, WS_OVERLAPPEDWINDOW);
/// What the frame adds to what is inside: left, top, and both together.
fn border(scale: f32) -> (i32, i32, i32, i32) {
    let mut r = RECT::default();
    unsafe {
        let _ = AdjustWindowRectExForDpi(&mut r, ORDINARY.1, false, ORDINARY.0, (scale * 96.0) as u32);
    }
    (-r.left, -r.top, r.right - r.left, r.bottom - r.top)
}
/// A window with a frame and a place on the taskbar, not shown yet. The place is the one with the frame, the size the one inside.
pub fn window(title: &str, place: (i32, i32), size: (i32, i32), scale: f32) -> Result<isize> {
    let b = border(scale);
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let h = CreateWindowExW(ORDINARY.0, FRAME, &HSTRING::from(title), ORDINARY.1, place.0, place.1, size.0 + b.2, size.1 + b.3, None, None, Some(hi.into()), None)?;
        Ok(id(h))
    }
}
/// The least room it needs inside.
pub fn least(size: (i32, i32), scale: f32) {
    let b = border(scale);
    LEAST.set((size.0 + b.2, size.1 + b.3));
}
/// What is inside its frame, on the desktop: `x, y, w, h`. `None` while it is minimised.
pub fn inside(h: isize) -> Option<(i32, i32, i32, i32)> {
    unsafe {
        let (h, mut r, mut p) = (hwnd(h), RECT::default(), POINT::default());
        if IsIconic(h).as_bool() || GetClientRect(h, &mut r).is_err() || !ClientToScreen(h, &mut p).as_bool() {
            return None;
        }
        Some((p.x, p.y, r.right, r.bottom)).filter(|i| i.2 > 0 && i.3 > 0)
    }
}
pub fn scale(h: isize) -> f32 {
    unsafe { GetDpiForWindow(hwnd(h)).max(96) as f32 / 96.0 }
}
/// A place or a size on the desktop.
type Pair = (i32, i32);
/// Where it is when it is neither maximised nor minimised, the size inside, and whether it is maximised.
pub fn resting(h: isize) -> Option<(Pair, Pair, bool)> {
    unsafe {
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        GetWindowPlacement(hwnd(h), &mut p).ok()?;
        let (r, b) = (p.rcNormalPosition, border(scale(h)));
        let max = p.showCmd == SW_SHOWMAXIMIZED.0 as u32 || p.showCmd == SW_SHOWMINIMIZED.0 as u32 && p.flags.contains(WPF_RESTORETOMAXIMIZED);
        Some(((r.left, r.top), (r.right - r.left - b.2, r.bottom - r.top - b.3), max))
    }
}
/// Bring it to the front, from wherever it is.
pub fn present(h: isize, max: Option<bool>, focused: bool) {
    unsafe {
        let how = match max {
            Some(true) => Some(SW_SHOWMAXIMIZED),
            Some(false) => Some(SW_SHOW),
            None if IsIconic(hwnd(h)).as_bool() => Some(SW_RESTORE),
            None => None,
        };
        if let Some(how) = how {
            let _ = ShowWindow(hwnd(h), how);
        }
    }
    if focused {
        focus(h);
    }
}
/// Its title and its colours.
pub fn dress(h: isize, title: &str, dark: bool, back: (u8, u8, u8)) {
    use windows::Win32::Graphics::Dwm::*;
    unsafe {
        let _ = SetWindowTextW(hwnd(h), &HSTRING::from(title));
        let on = BOOL::from(dark);
        let _ = DwmSetWindowAttribute(hwnd(h), DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4);
        let c = COLORREF(back.0 as u32 | (back.1 as u32) << 8 | (back.2 as u32) << 16);
        let _ = DwmSetWindowAttribute(hwnd(h), DWMWA_CAPTION_COLOR, &c as *const _ as _, 4);
    }
}
/// Move and resize a window without activating or redrawing it.
pub fn place(h: isize, x: i32, y: i32, w: i32, h_px: i32) {
    unsafe {
        let _ = SetWindowPos(hwnd(h), None, x, y, w, h_px, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW | SWP_NOOWNERZORDER);
    }
}
/// Let the window take clicks in these rounded boxes (`left, top, right, bottom, radius`) only.
pub fn region(input: isize, origin: (i32, i32), boxes: &[(i32, i32, i32, i32, i32)]) {
    let (ox, oy) = origin;
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        for (l, t, r, b, q) in boxes {
            let one = CreateRoundRectRgn(*l - ox, *t - oy, *r - ox + 1, *b - oy + 1, *q * 2, *q * 2);
            CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
            let _ = DeleteObject(one.into());
        }
        SetWindowRgn(hwnd(input), Some(all), false);
    }
}
pub fn visible(h: isize, on: bool) {
    unsafe {
        let _ = ShowWindow(hwnd(h), if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}
pub fn raise(h: isize) {
    unsafe {
        let _ = SetWindowPos(hwnd(h), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
    }
}
/// Put the two windows of a pair right above the desktop, below every other window. While the desktop is being shown, that is above
/// all of them.
pub fn sink(pair: [isize; 2]) {
    let class = |w: HWND| {
        let mut b = [0u16; 32];
        let n = unsafe { GetClassNameW(w, &mut b) };
        String::from_utf16_lossy(&b[..n.max(0) as usize])
    };
    let seen = |w: HWND| unsafe { IsWindowVisible(w).as_bool() };
    let topmost = |w: HWND| unsafe { GetWindowLongPtrW(w, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0;
    // The one with the icons is what people call the desktop.
    let desktop = |w: HWND| matches!(class(w).as_str(), "Progman" | "WorkerW") && seen(w) && unsafe { FindWindowExW(Some(w), None, w!("SHELLDLL_DefView"), None) }.is_ok();
    unsafe {
        let mut row = vec![];
        let mut at = GetTopWindow(None).ok();
        while let Some(w) = at.filter(|w| !desktop(*w)) {
            row.push(w);
            at = GetWindow(w, GW_HWNDNEXT).ok();
        }
        row.retain(|w| seen(*w));
        let ours = |w: &HWND| pair.contains(&id(*w));
        // They are there already.
        if at.is_some() && row.len() >= 2 && row[row.len() - 2..].iter().all(|w| ours(w) && !topmost(*w)) {
            return;
        }
        let put = |h: isize, after: HWND| drop(SetWindowPos(hwnd(h), Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER));
        let [show, input] = pair;
        for h in pair {
            // On top of everything that is not kept on top.
            put(h, HWND_TOPMOST);
            put(h, HWND_NOTOPMOST);
        }
        match (at, row.into_iter().rfind(|w| !ours(w) && !topmost(*w))) {
            (None, _) => pair.iter().for_each(|h| put(*h, HWND_BOTTOM)),
            (_, Some(last)) => {
                put(input, last);
                put(show, hwnd(input));
            }
            _ => {}
        }
    }
}
pub fn destroy(h: isize) {
    unsafe {
        let _ = DestroyWindow(hwnd(h));
    }
}
/// Make the thread that owns a window look at the list of events.
pub fn nudge(h: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(h)), WM_NULL, WPARAM(0), LPARAM(0));
    }
}
/// Does one of our windows hold the mouse?
pub fn captured() -> bool {
    unsafe { !GetCapture().is_invalid() }
}
pub fn capture(h: Option<isize>) {
    unsafe {
        match h {
            Some(h) => {
                SetCapture(hwnd(h));
            }
            None => {
                let _ = ReleaseCapture();
            }
        }
    }
}
pub fn cursor_confined() -> bool {
    unsafe {
        let mut r = RECT::default();
        GetClipCursor(&mut r).is_ok() && (r.right - r.left < GetSystemMetrics(SM_CXVIRTUALSCREEN) || r.bottom - r.top < GetSystemMetrics(SM_CYVIRTUALSCREEN))
    }
}
pub fn release_cursor() {
    unsafe {
        let _ = ClipCursor(None);
        if let Ok(arrow) = LoadCursorW(None, IDC_ARROW) {
            SetCursor(Some(arrow));
        }
    }
}
/// Take the keyboard.
pub fn focus(h: isize) {
    unsafe {
        smooth_platform::util::foreground(hwnd(h));
        let _ = SetFocus(Some(hwnd(h)));
    }
}
pub fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}
unsafe fn ime_string(c: HIMC, kind: IME_COMPOSITION_STRING) -> Option<String> {
    unsafe {
        let bytes = ImmGetCompositionStringW(c, kind, None, 0);
        if bytes < 0 {
            return None;
        }
        if bytes == 0 {
            return Some(String::new());
        }
        let mut buf = vec![0u16; bytes as usize / 2];
        let got = ImmGetCompositionStringW(c, kind, Some(buf.as_mut_ptr() as *mut _), bytes as u32);
        if got < 0 {
            return None;
        }
        buf.truncate(got as usize / 2);
        Some(String::from_utf16_lossy(&buf))
    }
}
fn utf16_to_char_offset(s: &str, utf16_pos: usize) -> usize {
    let mut units = 0;
    for (i, ch) in s.chars().enumerate() {
        if units >= utf16_pos {
            return i;
        }
        units += ch.len_utf16();
    }
    s.chars().count()
}
unsafe fn ime_cursor(c: HIMC, text: &str) -> usize {
    let pos = unsafe { ImmGetCompositionStringW(c, GCS_CURSORPOS, None, 0) };
    if pos <= 0 {
        0
    } else {
        utf16_to_char_offset(text, pos as usize)
    }
}
/// Tell the input method where the caret is, so its candidate window opens next to it.
pub fn caret(h: isize, x: i32, y: i32, height: i32) {
    unsafe {
        let c = ImmGetContext(hwnd(h));
        if !c.is_invalid() {
            let p = POINT { x, y };
            let _ = ImmSetCompositionWindow(c, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: p, rcArea: Default::default() });
            let _ = ImmSetCandidateWindow(c, &CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: p, rcArea: RECT { left: x, top: y, right: x + 1, bottom: y + height + 3 } });
            let _ = ImmReleaseContext(hwnd(h), c);
        }
    }
}
/// Cancel any active input-method composition on this window.
pub fn cancel_ime(h: isize) {
    unsafe {
        let c = ImmGetContext(hwnd(h));
        if !c.is_invalid() {
            let _ = ImmNotifyIME(c, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
            let _ = ImmReleaseContext(hwnd(h), c);
        }
    }
}

/// Others can see that this copy runs beside the taskbar.
pub fn mark_trial(host: isize) {
    unsafe {
        let _ = SetPropW(hwnd(host), w!("Trial"), Some(HANDLE(1 as _)));
    }
}
/// The bar, if it is running: its process, and whether it runs beside the taskbar.
pub fn shell() -> Option<(u32, bool)> {
    unsafe {
        let h = FindWindowW(Role::Shell.host(), &home(Role::Shell)).ok()?;
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        Some((pid, !GetPropW(h, w!("Trial")).is_invalid())).filter(|s| s.0 != 0)
    }
}
/// The hidden window of that copy, or 0.
pub fn host_of(role: Role) -> isize {
    unsafe { FindWindowW(role.host(), &home(role)) }.map_or(0, id)
}
/// Whether an instance is running and has come far enough to be spoken to.
pub fn there(role: Role) -> bool {
    host_of(role) != 0
}
/// Send a request to the instance that is already running. Gives back the number of its process.
pub fn call(role: Role, c: Call) -> Option<u32> {
    tell(role, c, 0)
}
/// The same request to every copy there is, but not to this one.
pub fn call_others(c: Call) {
    tell_others(c, 0);
}
pub fn tell_others(c: Call, more: usize) {
    for r in Role::ALL.into_iter().chain(slips()) {
        if Some(r) != ROLE.get() {
            tell(r, c, more);
        }
    }
}
/// The same with a word more about it.
pub fn tell(role: Role, c: Call, more: usize) -> Option<u32> {
    unsafe {
        let h = FindWindowW(role.host(), &home(role)).ok()?;
        // That one shows nothing.
        if !matches!(c, Call::Clips | Call::Notes) {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let post = |m, w| PostMessageW(Some(h), m, WPARAM(w), LPARAM(more as isize));
        // Every version knows the first one. A copy with more rights than this one only hears the second.
        let done = post(call_message(), c as usize).or_else(|e| if c == Call::Show { post(show_message(), 0) } else { Err(e) });
        done.ok().map(|_| pid)
    }
}
/// What came of a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Done,
    /// There is no such copy, or no longer.
    Nobody,
    /// It does not react. The number of its process.
    Silence(u32),
}
/// Make a request, and wait until it has been carried out. Only for those that `answer`.
pub fn ask(role: Role, c: Call, time: std::time::Duration) -> Answer {
    let since = std::time::Instant::now();
    // Another one each time.
    let number = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.as_nanos() as usize >> 1 | 1) & isize::MAX as usize;
    unsafe {
        let Ok(h) = FindWindowW(role.host(), &home(role)) else { return Answer::Nobody };
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if tell(role, c, number).is_none() {
            return if IsWindow(Some(h)).as_bool() { Answer::Silence(pid) } else { Answer::Nobody };
        }
        while since.elapsed() < time {
            if GetPropW(h, DONE).0 as usize == number {
                return Answer::Done;
            }
            if !IsWindow(Some(h)).as_bool() {
                return Answer::Nobody;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Answer::Silence(pid)
    }
}
/// It has been carried out.
pub fn answer(number: usize) {
    if number != 0 && HOST.get() != 0 {
        unsafe {
            let _ = SetPropW(hwnd(HOST.get()), DONE, Some(HANDLE(number as _)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requests_travel_as_numbers() {
        for c in Call::ALL {
            assert_eq!(Call::of(c as usize), c);
        }
        // What a later version may ask for, and what the first one sent.
        assert_eq!([Call::of(0), Call::of(99)], [Call::Show; 2]);
        assert_eq!((Call::Show as usize, Call::Quit as usize), (1, 2), "every version so far understands these");
    }
    #[test]
    fn a_click_ends_and_deletes_nothing() {
        let harm = [Call::Quit, Call::Restart, Call::ClearClips, Call::ClearLists, Call::ClearScreen, Call::ClearAll];
        for m in [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_LBUTTONDBLCLK, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_CONTEXTMENU, windows::Win32::UI::Shell::NIN_SELECT] {
            for uid in [0u32, 1, 7, 0x7fff, 0x8000, 0xffff] {
                // As it is sent here, and as another shell may do it.
                let l = (uid << 16) | m;
                for more in [l as usize, l as i32 as isize as usize] {
                    assert!(harm.iter().all(|c| !c.meant(more)), "{m:x} {uid:x}");
                }
            }
        }
        // And what copies send.
        let nanos = 1_800_000_000_000_000_000usize >> 1 | 1;
        for more in [0, 1, crate::desk::number(smooth_core::release::Version::own()), nanos, (nanos >> 16 << 16) | WM_LBUTTONUP as usize] {
            assert!(harm.iter().all(|c| c.meant(more)), "{more}");
        }
        assert!(Call::DropClip.meant(WM_LBUTTONUP as usize), "the number of a clip may be any");
    }
    #[test]
    fn the_tray_knows_every_window_here() {
        let names = Role::ALL.iter().map(|r| r.host()).chain([Role::Slip(0).host(), CLASS, FRAME]);
        for n in names {
            let n = unsafe { n.to_string() }.unwrap();
            assert!(smooth_platform::tray::of_smooth(&n, None, ""), "{n}");
        }
    }
    #[test]
    fn each_role_is_found_by_its_own_name() {
        let names: std::collections::HashSet<String> = Role::ALL.iter().map(|r| unsafe { r.host().to_string() }.unwrap()).collect();
        assert_eq!(names.len(), Role::ALL.len());
        assert!(names.contains("SmoothShellHost"), "an older copy looks for this one");
    }
    #[test]
    fn utf16_cursor_handles_cjk_and_surrogates() {
        assert_eq!(utf16_to_char_offset("hai'hao", 3), 3);
        assert_eq!(utf16_to_char_offset("明天下午", 2), 2);
        assert_eq!(utf16_to_char_offset("a😀b", 3), 2);
        assert_eq!(utf16_to_char_offset("a😀b", 4), 3);
        assert_eq!(utf16_to_char_offset("a😀b", 99), 3);
    }
}
