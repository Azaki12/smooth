//! Steps that can be taken back, and forward again.

/// So many are remembered.
const MOST: usize = 60;

#[derive(Clone, Debug)]
pub struct Undo<T> {
    past: Vec<T>,
    next: Vec<T>,
    /// How it was at the last look; nothing before the first.
    now: Option<T>,
}
impl<T> Default for Undo<T> {
    fn default() -> Self {
        Undo { past: vec![], next: vec![], now: None }
    }
}
impl<T: Clone> Undo<T> {
    /// How it was at the last look.
    pub fn now(&self) -> Option<&T> {
        self.now.as_ref()
    }
    /// From here on, and never further back.
    pub fn begin(&mut self, now: T) {
        *self = Undo { now: Some(now), ..Default::default() };
    }
    pub fn end(&mut self) {
        *self = Undo::default();
    }
    /// How it is now. If that is not the same as at the last look, it was a step.
    pub fn look(&mut self, now: T, same: impl Fn(&T, &T) -> bool) {
        let step = self.now.as_ref().is_some_and(|was| !same(was, &now));
        if let Some(was) = self.now.replace(now).filter(|_| step) {
            self.past.push(was);
            self.next.clear();
            if self.past.len() > MOST {
                self.past.remove(0);
            }
        }
    }
    /// The last step is done only now: what it left is this.
    pub fn amend(&mut self, now: T) {
        self.now = Some(now);
    }
    pub fn back(&mut self) -> Option<T> {
        let to = self.past.pop()?;
        self.next.extend(self.now.replace(to.clone()));
        Some(to)
    }
    pub fn again(&mut self) -> Option<T> {
        let to = self.next.pop()?;
        self.past.extend(self.now.replace(to.clone()));
        Some(to)
    }
    pub fn can(&self) -> (bool, bool) {
        (!self.past.is_empty(), !self.next.is_empty())
    }
}

/// Whether what is in both lists has the same order. What came or went by itself is nobody's step.
pub fn same_order(a: &[String], b: &[String]) -> bool {
    a.iter().filter(|x| b.contains(x)).eq(b.iter().filter(|x| a.contains(x)))
}
/// `old` again, with what has come since at its end.
pub fn order_again(old: &[String], now: &[String]) -> Vec<String> {
    old.iter().chain(now.iter().filter(|x| !old.contains(x))).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn undo(steps: &[i32]) -> Undo<i32> {
        let mut u = Undo::default();
        u.begin(steps[0]);
        steps[1..].iter().for_each(|s| u.look(*s, |a, b| a == b));
        u
    }
    #[test]
    fn each_step_can_be_taken_back_and_forward() {
        let mut u = undo(&[1, 2, 2, 3]);
        assert_eq!((u.back(), u.back(), u.back()), (Some(2), Some(1), None));
        assert_eq!((u.again(), u.again(), u.again()), (Some(2), Some(3), None));
        assert_eq!(u.can(), (true, false));
        // What was put back is not a step of its own.
        u.back();
        u.look(2, |a, b| a == b);
        assert_eq!(u.can(), (true, true));
        // After something else there is no way forward.
        u.look(9, |a, b| a == b);
        assert_eq!((u.can(), u.back()), ((true, false), Some(2)));
    }
    #[test]
    fn nothing_from_before_and_not_for_ever() {
        let mut u: Undo<i32> = Undo::default();
        u.look(1, |a, b| a == b);
        assert_eq!(u.can(), (false, false));
        u.end();
        assert!(u.now().is_none() && u.back().is_none());
        let mut u = undo(&(0..200).collect::<Vec<_>>());
        assert_eq!(std::iter::from_fn(|| u.back()).count(), MOST);
    }
    #[test]
    fn apps_that_come_and_go_are_no_step() {
        let v = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        assert!(same_order(&v("a b c"), &v("a c d")));
        assert!(!same_order(&v("a b c"), &v("b a c")));
        assert_eq!(order_again(&v("a b c"), &v("c d a")), v("a b c d"));
    }
}
