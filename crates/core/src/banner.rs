//! The banner Windows shows a notification in stays out of sight while the pill tells the same. A call, an alarm or a reminder can only be
//! answered there, and stays until it is, so for those the banner may be seen.
use std::time::{Duration, Instant};

/// What rings is sometimes read before its banner comes up.
pub const AHEAD: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct Banner {
    open: bool,
    rang: Option<Instant>,
}
impl Banner {
    /// Windows has brought the banner up, or taken it away.
    pub fn is_up(&mut self, up: bool) {
        self.open = up;
        if !up {
            self.rang = None;
        }
    }
    /// Something came that has to be answered.
    pub fn rings(&mut self, now: Instant) {
        self.rang = Some(now);
    }
    /// Whether the banner may be seen now.
    pub fn may_be_seen(&self, now: Instant) -> bool {
        self.rang.is_some_and(|t| self.open || now.saturating_duration_since(t) < AHEAD)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_what_rings_is_seen_and_only_as_long_as_it_does() {
        let (mut b, t) = (Banner::default(), Instant::now());
        let late = t + Duration::from_secs(600);
        b.is_up(true);
        assert!(!b.may_be_seen(t), "a message");
        b.rings(t);
        assert!(b.may_be_seen(t) && b.may_be_seen(late), "a call waits for its answer");
        b.is_up(false);
        assert!(!b.may_be_seen(late));
        b.is_up(true);
        assert!(!b.may_be_seen(late), "the next message");
    }
    #[test]
    fn a_call_may_be_read_before_its_banner_is_there() {
        let (mut b, t) = (Banner::default(), Instant::now());
        b.rings(t);
        assert!(b.may_be_seen(t));
        assert!(!b.may_be_seen(t + AHEAD), "it never came");
        b.is_up(true);
        assert!(b.may_be_seen(t + AHEAD));
    }
}
