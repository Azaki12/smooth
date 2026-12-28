//! Something is dragged over the bar, on its way to a window that is not in sight. Resting on an app brings its window forward, as the taskbar of
//! Windows does.
use std::time::Duration;

/// Long enough for a pointer that only passes by.
pub const REST: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, PartialEq)]
pub enum Over {
    /// The icon of an app.
    App(String),
    /// The picture of a window.
    Window(isize),
    /// A folder of apps.
    Folder(String),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Bring that window forward.
    Show(isize),
    /// There are several, so show them all.
    Choose(String),
    /// Show what is in that folder.
    Open(String),
    /// Nothing is started just because something was dragged over it.
    Nothing,
}

/// What the pointer rests on.
#[derive(Debug, Default)]
pub struct Through(Option<Over>);
impl Through {
    /// It is there now. `true` when that is something else than before, so the time starts over.
    pub fn at(&mut self, over: Option<Over>) -> bool {
        let new = self.0 != over;
        self.0 = over;
        new
    }
    /// It has rested there. `windows`: those of an app, front to back.
    pub fn rested(&self, windows: impl Fn(&str) -> Vec<isize>) -> Step {
        match &self.0 {
            Some(Over::Window(h)) => Step::Show(*h),
            Some(Over::Folder(id)) => Step::Open(id.clone()),
            Some(Over::App(id)) => match windows(id)[..] {
                [] => Step::Nothing,
                [one] => Step::Show(one),
                _ => Step::Choose(id.clone()),
            },
            None => Step::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn windows(id: &str) -> Vec<isize> {
        match id {
            "one" => vec![7],
            "two" => vec![8, 9],
            _ => vec![],
        }
    }
    #[test]
    fn a_window_comes_forward_and_several_are_shown() {
        let mut t = Through::default();
        let mut step = |o| {
            t.at(Some(o));
            t.rested(windows)
        };
        assert_eq!(step(Over::App("one".into())), Step::Show(7));
        assert_eq!(step(Over::App("two".into())), Step::Choose("two".into()));
        assert_eq!(step(Over::Window(9)), Step::Show(9));
        assert_eq!(step(Over::App("closed".into())), Step::Nothing);
    }
    #[test]
    fn the_time_starts_over_only_on_something_else() {
        let mut t = Through::default();
        assert!(!t.at(None));
        assert!(t.at(Some(Over::App("one".into()))));
        assert!(!t.at(Some(Over::App("one".into()))), "a drag is reported all the time, also when it rests");
        assert!(t.at(Some(Over::App("two".into()))));
        assert!(t.at(None));
        assert_eq!(t.rested(windows), Step::Nothing);
    }
}
