// Responsibility: The bounded navigation stack — push, replace, back, forward.

// History is where hand-rolled shells break, always in the same three ways: a
// navigation to the route you are already on appends a duplicate entry, `back`
// past the root underflows, and the "forward" entries are not discarded when you
// push after going back. All three are in this file, with tests, because a
// router that gets them wrong feels broken in a way no feature makes up for.

use crate::route::Route;

/// How many entries are kept. Past this the oldest is dropped, because a shell
/// that has been open for a week should not hold a week of history.
pub const DEFAULT_CAPACITY: usize = 64;

/// A navigation stack with a cursor.
#[derive(Clone, Debug)]
pub struct History<R: Route> {
    entries: Vec<R>,
    cursor: usize,
    capacity: usize,
}

impl<R: Route> History<R> {
    /// A stack holding just the starting route.
    pub fn new(root: R) -> Self {
        Self {
            entries: vec![root],
            cursor: 0,
            capacity: DEFAULT_CAPACITY,
        }
    }

    /// The same, with a different bound.
    pub fn with_capacity(root: R, capacity: usize) -> Self {
        Self {
            entries: vec![root],
            cursor: 0,
            capacity: capacity.max(1),
        }
    }

    /// The route the cursor is on.
    pub fn current(&self) -> &R {
        self.entries.get(self.cursor).unwrap_or(&self.entries[0])
    }

    /// Every entry, oldest first.
    pub fn entries(&self) -> &[R] {
        &self.entries
    }

    /// The cursor's position.
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// The number of entries — the "how deep am I" question.
    pub fn depth(&self) -> usize {
        self.entries.len()
    }

    /// Whether `back` would move.
    pub fn can_go_back(&self) -> bool {
        self.cursor > 0
    }

    /// Whether `forward` would move.
    pub fn can_go_forward(&self) -> bool {
        self.cursor + 1 < self.entries.len()
    }

    /// Whether `route` would move the stack — the one rule `push` and `replace`
    /// both apply, stated once so a caller can ask before the write.
    ///
    /// Re-navigating to where you are is not a navigation: it is the single most
    /// common history bug, and the router warms its loaders only for a landing.
    pub fn moves(&self, route: &R) -> bool {
        self.current() != route
    }

    /// Navigates forward, discarding the forward entries.
    ///
    /// Returns `false` when `route` is already current: re-navigating to where
    /// you are is not a navigation, and it is the single most common history bug.
    pub fn push(&mut self, route: R) -> bool {
        if !self.moves(&route) {
            return false;
        }
        self.entries.truncate(self.cursor + 1);
        self.entries.push(route);
        if self.entries.len() > self.capacity {
            let overflow = self.entries.len() - self.capacity;
            self.entries.drain(0..overflow);
        }
        self.cursor = self.entries.len() - 1;
        true
    }

    /// Overwrites the current entry.
    ///
    /// What a settings sub-page's first navigation uses: with `push`, Back takes
    /// the user to a tab they never visited.
    pub fn replace(&mut self, route: R) -> bool {
        if !self.moves(&route) {
            return false;
        }
        self.entries.truncate(self.cursor + 1);
        if let Some(slot) = self.entries.get_mut(self.cursor) {
            *slot = route;
            return true;
        }
        false
    }

    /// Steps back, reporting whether it moved.
    pub fn back(&mut self) -> bool {
        if !self.can_go_back() {
            return false;
        }
        self.cursor -= 1;
        true
    }

    /// Steps forward, reporting whether it moved.
    pub fn forward(&mut self) -> bool {
        if !self.can_go_forward() {
            return false;
        }
        self.cursor += 1;
        true
    }

    /// Rebases onto a restored location — the "reopen where you were" path.
    ///
    /// The restored route becomes the only entry: a history whose entries the
    /// process cannot reconstruct would otherwise offer a Back that lands
    /// somewhere arbitrary.
    pub fn reset(&mut self, route: R) {
        self.entries = vec![route];
        self.cursor = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::LinkError;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Test {
        A,
        B,
        C,
    }

    impl Route for Test {
        fn to_uri(&self) -> String {
            match self {
                Self::A => "riode://a".into(),
                Self::B => "riode://b".into(),
                Self::C => "riode://c".into(),
            }
        }

        fn from_uri(uri: &str) -> Result<Self, LinkError> {
            match uri {
                "riode://a" => Ok(Self::A),
                "riode://b" => Ok(Self::B),
                "riode://c" => Ok(Self::C),
                other => Err(LinkError::UnknownRoute(other.into())),
            }
        }
    }

    #[test]
    fn re_navigating_to_the_current_route_is_a_no_op() {
        let mut history = History::new(Test::A);
        assert!(!history.push(Test::A));
        assert_eq!(history.depth(), 1);
    }

    #[test]
    fn pushing_after_back_discards_forward_entries() {
        let mut history = History::new(Test::A);
        assert!(history.push(Test::B));
        assert!(history.push(Test::C));
        assert!(history.back());
        assert!(history.push(Test::A));
        assert_eq!(history.entries(), &[Test::A, Test::B, Test::A]);
        assert!(!history.can_go_forward());
    }

    #[test]
    fn back_at_the_root_reports_no_move() {
        let mut history = History::new(Test::A);
        assert!(!history.back());
        assert!(!history.can_go_back());
    }

    #[test]
    fn capacity_drops_the_oldest_entry() {
        let mut history = History::with_capacity(Test::A, 2);
        history.push(Test::B);
        history.push(Test::C);
        assert_eq!(history.entries(), &[Test::B, Test::C]);
        assert_eq!(history.current(), &Test::C);
    }

    #[test]
    fn replace_keeps_the_depth() {
        let mut history = History::new(Test::A);
        assert!(history.replace(Test::B));
        assert_eq!(history.depth(), 1);
        assert_eq!(history.current(), &Test::B);
    }

    #[test]
    fn replace_discards_the_forward_history_tail() {
        let mut history = History::new(Test::A);
        history.push(Test::B);
        history.push(Test::C);
        history.back();

        assert!(history.replace(Test::C));
        assert_eq!(history.entries(), &[Test::A, Test::C]);
        assert!(!history.can_go_forward());
    }
}
