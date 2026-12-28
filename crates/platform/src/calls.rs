//! Calls, alarms and reminders: notifications that stay until somebody presses one of their buttons. Windows gives nobody but its own banner
//! the means to answer them. So the banner is read and its buttons are pressed the way a screen reader does it, which works while it is
//! out of sight.
use crate::banners;
use crate::Post;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;

/// More buttons than that do not fit into the pill.
const BUTTONS: usize = 3;
/// The banner comes up after the notification is listed, and waits for the one before it to go.
const WAITS: Duration = Duration::from_secs(10);
/// What is on a banner that is up can be read by then, and what was pressed is gone.
const COMES: Duration = Duration::from_secs(2);
const AGAIN: Duration = Duration::from_millis(100);
const CLOSES: Duration = Duration::from_millis(350);
/// Windows ignores what is pressed while the banner is still coming up.
const SETTLES: Duration = Duration::from_millis(1000);
/// Explorer and its helpers sometimes hang. Nobody waits longer than that for an answer.
const PATIENCE: u32 = 2000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Call {
    /// Tells it from the others on the banner.
    pub key: String,
    pub app: String,
    pub title: String,
    pub body: String,
    pub buttons: Vec<String>,
    /// What can be chosen before a button is pressed, usually for how long an alarm sleeps.
    pub choices: Vec<String>,
    pub chosen: usize,
    /// It asks for something else too, such as words to send.
    pub more: bool,
}
impl Call {
    /// Whether nothing is missing when only this is shown.
    pub fn whole(&self) -> bool {
        !self.more && (1..=BUTTONS).contains(&self.buttons.len()) && self.buttons.iter().all(|b| !b.is_empty()) && self.choices.iter().all(|c| !c.is_empty())
    }
}
#[derive(Clone, Debug)]
pub enum Cmd {
    /// What is there now?
    Look,
    /// One has come, so there has to be something.
    Find,
    /// Press that button of a call, with what was chosen.
    Press(Call, usize),
    /// Press the words, not a button.
    Open(Call),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub all: Vec<Call>,
    /// What was asked for did not work, or is not there.
    pub failed: bool,
}

struct Reader(IUIAutomation, IUIAutomationCondition);
impl Reader {
    fn new() -> Result<Reader> {
        unsafe {
            let a: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            if let Ok(a) = a.cast::<IUIAutomation2>() {
                let _ = a.SetConnectionTimeout(PATIENCE);
                let _ = a.SetTransactionTimeout(PATIENCE);
                // A button is pressed without the keyboard going there.
                let _ = a.SetAutoSetFocus(false);
            }
            let all = a.CreateTrueCondition()?;
            Ok(Reader(a, all))
        }
    }
    fn under(&self, e: &IUIAutomationElement, how: TreeScope) -> Result<Vec<IUIAutomationElement>> {
        unsafe {
            let v = e.FindAll(how, &self.1)?;
            (0..v.Length()?).map(|i| v.GetElement(i)).collect()
        }
    }
    fn views(&self) -> Result<Vec<(IUIAutomationElement, Call)>> {
        let mut out = vec![];
        for h in banners::up() {
            for e in self.under(&unsafe { self.0.ElementFromHandle(h)? }, TreeScope_Descendants)? {
                // Those that stay have a name of their own there.
                let id = unsafe { e.CurrentAutomationId()? }.to_string();
                if id.starts_with("PriorityToastView") {
                    let c = self.read(&e, &id)?;
                    out.push((e, c));
                }
            }
        }
        Ok(out)
    }
    fn read(&self, view: &IUIAutomationElement, id: &str) -> Result<Call> {
        let mut c = Call::default();
        let mut pickers = 0;
        for e in self.under(view, TreeScope_Descendants)? {
            let (what, name) = unsafe { (e.CurrentAutomationId()?.to_string(), e.CurrentName()?.to_string()) };
            match what.as_str() {
                "SenderName" => c.app = name,
                "Title" => c.title = name,
                "MessageText" if c.body.is_empty() => c.body = name,
                "MessageText" => c.body += &format!("\n{name}"),
                "VerbButton" => c.buttons.push(name),
                "Edit" => c.more = true,
                "Picker" => {
                    pickers += 1;
                    (c.choices, c.chosen) = choices(&e)?;
                }
                _ => {}
            }
        }
        c.more |= pickers > 1;
        c.key = format!("{id}\n{}\n{}\n{}", c.app, c.title, c.body);
        Ok(c)
    }
    fn find(&self, call: &Call) -> Result<IUIAutomationElement> {
        self.views()?.into_iter().find(|v| v.1.key == call.key && v.1.buttons == call.buttons).map(|v| v.0).ok_or_else(gone)
    }
    fn press(&self, call: &Call, button: usize) -> Result<()> {
        let view = self.find(call)?;
        let all = self.under(&view, TreeScope_Descendants)?;
        let named = |id: &str| all.iter().filter(|e| unsafe { e.CurrentAutomationId() }.is_ok_and(|n| n == id)).collect::<Vec<_>>();
        if let (Some(want), Some(p)) = (call.choices.get(call.chosen), named("Picker").first()) {
            self.choose(p, want)?;
        }
        invoke(named("VerbButton").get(button).ok_or_else(gone)?)
    }
    fn choose(&self, picker: &IUIAutomationElement, want: &str) -> Result<()> {
        let is = || choices(picker).map(|(all, i)| all.get(i).is_some_and(|c| c == want));
        if is()? {
            return Ok(());
        }
        unsafe {
            // Only an open list lets one of its lines be chosen.
            let list: IUIAutomationExpandCollapsePattern = picker.GetCurrentPatternAs(UIA_ExpandCollapsePatternId)?;
            list.Expand()?;
            let line =
                self.under(picker, TreeScope_Descendants)?.into_iter().find(|e| e.CurrentControlType().is_ok_and(|t| t == UIA_ListItemControlTypeId) && e.CurrentName().is_ok_and(|n| n == want));
            let done = line.ok_or_else(gone).and_then(|l| l.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)?.Select());
            let _ = list.Collapse();
            done?;
        }
        // Rather press nothing than sleep for the wrong time.
        let since = Instant::now();
        while !is()? {
            if since.elapsed() > Duration::from_millis(600) {
                return Err(gone());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // While the list closes, a button takes no notice.
        std::thread::sleep(CLOSES);
        Ok(())
    }
}
fn gone() -> Error {
    Error::new(windows::Win32::Foundation::E_FAIL, "it is not there")
}
fn invoke(e: &IUIAutomationElement) -> Result<()> {
    unsafe { e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke() }
}
/// All there is in a closed list, and which of it is chosen.
fn choices(picker: &IUIAutomationElement) -> Result<(Vec<String>, usize)> {
    unsafe {
        let now: IUIAutomationSelectionPattern = picker.GetCurrentPatternAs(UIA_SelectionPatternId)?;
        let now = now.GetCurrentSelection()?;
        let now = if now.Length()? > 0 { now.GetElement(0)?.CurrentName()?.to_string() } else { String::new() };
        let list: IUIAutomationItemContainerPattern = picker.GetCurrentPatternAs(UIA_ItemContainerPatternId)?;
        let (mut out, mut last): (Vec<String>, Option<IUIAutomationElement>) = (vec![], None);
        while let Ok(e) = list.FindItemByProperty(last.as_ref(), UIA_PROPERTY_ID(0), &VARIANT::default()) {
            out.push(e.CurrentName()?.to_string());
            last = Some(e);
            if out.len() > 30 {
                break;
            }
        }
        let chosen = out.iter().position(|c| *c == now).unwrap_or(0);
        Ok((out, chosen))
    }
}

/// Whether there is no point in waiting any longer for what has come. `up` is for how long there has been a banner.
fn enough(there: bool, up: Option<Duration>, waited: Duration) -> bool {
    there || up.is_some_and(|d| d > COMES) || waited > WAITS
}

pub fn start(post: Post<Event>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    crate::util::thread("calls", move || {
        // Not before it is needed: most days it never is.
        let mut reader = None;
        // Since when each of them is there.
        let mut since_when: Vec<(String, Instant)> = vec![];
        // Since when one is expected, and since when there is a banner for it to be on.
        let mut expected: Option<(Instant, Option<Instant>)> = None;
        loop {
            // Meanwhile another one can be answered.
            let cmd = match expected {
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(_) => rx.recv_timeout(AGAIN),
            };
            let cmd = match cmd {
                Ok(c) => c,
                Err(RecvTimeoutError::Timeout) => Cmd::Find,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            if matches!(cmd, Cmd::Look) && banners::up().is_empty() {
                post(Event { all: vec![], failed: false });
                continue;
            }
            if reader.is_none() {
                reader = Reader::new().ok();
            }
            let Some(r) = &reader else {
                post(Event { all: vec![], failed: true });
                continue;
            };
            let all = || r.views().map(|v| v.into_iter().map(|v| v.1).collect::<Vec<_>>());
            let (did, mut found) = match &cmd {
                Cmd::Look => (true, all()),
                Cmd::Find => {
                    let (since, up) = expected.get_or_insert_with(|| (Instant::now(), None));
                    *up = up.or(Some(Instant::now())).filter(|_| !banners::up().is_empty());
                    let found = all();
                    let mut there = false;
                    if let Ok(v) = &found {
                        // The same alarm may ring again.
                        since_when.retain(|s| v.iter().any(|c| c.key == s.0));
                        there = v.iter().any(|c| !since_when.iter().any(|s| s.0 == c.key));
                    }
                    if !enough(there, up.map(|t| t.elapsed()), since.elapsed()) {
                        continue;
                    }
                    expected = None;
                    (found.as_ref().is_ok_and(|v| !v.is_empty()), found)
                }
                Cmd::Press(c, _) | Cmd::Open(c) => {
                    if let Some(s) = since_when.iter().find(|s| s.0 == c.key) {
                        std::thread::sleep(SETTLES.saturating_sub(s.1.elapsed()));
                    }
                    let did = match &cmd {
                        Cmd::Press(_, button) => r.press(c, *button),
                        _ => r.find(c).and_then(|v| invoke(&v)),
                    };
                    // It fades out, and is still there meanwhile.
                    let since = Instant::now();
                    loop {
                        let found = all();
                        let there = found.as_ref().is_ok_and(|v| v.iter().any(|v| v.key == c.key));
                        if did.is_err() || !there || since.elapsed() > COMES {
                            // One that does not go wants something else as well.
                            break (did.is_ok() && !there, found);
                        }
                        std::thread::sleep(AGAIN);
                    }
                }
            };
            let failed = !did || found.is_err();
            if let Ok(v) = &found {
                since_when.retain(|s| v.iter().any(|c| c.key == s.0));
                for c in v {
                    if !since_when.iter().any(|s| s.0 == c.key) {
                        since_when.push((c.key.clone(), Instant::now()));
                        expected = None;
                    }
                }
            }
            post(Event { all: std::mem::replace(&mut found, Ok(vec![])).unwrap_or_default(), failed });
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_pill_cannot_show_is_left_to_windows() {
        let text = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let c = |b: &[&str]| Call { buttons: text(b), ..Default::default() };
        assert!(c(&["Dismiss"]).whole() && c(&["Snooze", "Dismiss"]).whole() && c(&["a", "b", "c"]).whole());
        assert!(!c(&[]).whole(), "nothing to press");
        assert!(!c(&["a", "b", "c", "d"]).whole());
        assert!(!c(&["Answer", ""]).whole(), "only a picture, which cannot be read");
        assert!(!Call { more: true, ..c(&["Send"]) }.whole());
        assert!(Call { choices: text(&["5 minutes", "1 hour"]), ..c(&["Snooze"]) }.whole());
    }
    #[test]
    fn a_banner_may_take_its_time() {
        let s = Duration::from_secs;
        assert!(enough(true, None, s(0)));
        assert!(!enough(false, None, s(3)), "the banner is not there yet");
        assert!(!enough(false, Some(s(1)), s(4)), "it has only come up");
        assert!(enough(false, Some(s(3)), s(4)), "it is up, but cannot be read");
        assert!(enough(false, None, s(11)), "it never came");
    }
    #[test]
    #[ignore = "presses the buttons of real notifications; somebody has to send the two it waits for"]
    fn on_the_real_desktop() {
        let (tx, rx) = channel();
        let to = start(std::sync::Arc::new(move |e| drop(tx.send(e))));
        let next = |c: Cmd| {
            to.send(c).unwrap();
            rx.recv_timeout(Duration::from_secs(8)).unwrap()
        };
        banners::hide();
        let wait = || {
            let since = Instant::now();
            loop {
                let e = next(Cmd::Look);
                if !e.all.is_empty() || since.elapsed() > Duration::from_secs(12) {
                    return e.all;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut one = wait().remove(0);
            eprintln!("{one:?}");
            assert!(one.whole());
            assert_eq!((one.choices.len(), one.chosen, one.buttons.len()), (3, 0, 2));
            one.chosen = 2;
            let since = Instant::now();
            let e = next(Cmd::Press(one.clone(), 1));
            eprintln!("pressed after {:?}: {e:?}", since.elapsed());
            assert!(!e.failed && e.all.is_empty());
            assert!(next(Cmd::Press(one, 1)).failed, "it is gone");
            let two = wait().remove(0);
            eprintln!("{two:?}");
            let e = next(Cmd::Press(two, 0));
            assert!(!e.failed && e.all.is_empty());
        }));
        banners::show();
        assert!(crate::taskbar::finish(Duration::from_secs(5)));
        r.unwrap();
    }
}
