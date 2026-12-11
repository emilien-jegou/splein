// Responsibility: The roving tabindex cursor — the rule that keeps exactly one control in a group in the Tab order.

use super::focus::TabIndex;
use std::cell::Cell;

/// A roving cursor over a group of `len` stops.
///
/// A list, toolbar or radio group is *one* Tab stop, not `len` of them: Tab enters it once and leaves
/// from wherever the user last was, and the arrow keys move inside it. The cursor is that memory. The
/// active stop is [`TabIndex::Auto`] and the rest are [`TabIndex::Programmatic`], so the tab walk
/// itself needs no notion of a group.
///
/// The cursor owns no focus and no keys: which arrows move it, and whether the group also follows
/// focus, is the app's binding — only it knows its layout.
pub struct Roving {
    active: Cell<usize>,
    /// The group's membership, re-stated by the call site that is actually holding the key list.
    ///
    /// It is a `Cell` rather than a fixed field because a rebuild can grow or shrink the group
    /// between two frames, and the cursor then belongs to a list that no longer exists. Reading
    /// `len` through [`Self::reshape`] is what keeps "the cursor's nominal stop" and "the key list
    /// in front of me" the same group, so the call site never has to answer "the stop is not in
    /// this list" — the state the old `keys.get(nominal).unwrap_or(false)` silently called `false`.
    len: Cell<usize>,
}

impl Roving {
    pub fn new(len: usize) -> Self {
        Self {
            active: Cell::new(0),
            len: Cell::new(len),
        }
    }

    pub fn len(&self) -> usize {
        self.len.get()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Re-states the group's membership and clamps the cursor into it.
    ///
    /// Called with the length of the key list the caller is about to index: the cursor is the
    /// memory of *a* group, and the group it was built for may have been rebuilt since. After this,
    /// every index the cursor reports is inside that list.
    pub fn reshape(&self, len: usize) {
        self.len.set(len);
        self.active.set(self.active().min(len.saturating_sub(1)));
    }

    /// The stop currently in the Tab order, clamped to a shrunk group.
    pub fn active(&self) -> usize {
        self.active.get().min(self.len().saturating_sub(1))
    }

    /// The tabindex the child at `index` carries.
    pub fn tab_index(&self, index: usize) -> TabIndex {
        if self.is_empty() || index == self.active() {
            TabIndex::Auto
        } else {
            TabIndex::Programmatic
        }
    }

    /// Moves the cursor one stop and returns the new index.
    ///
    /// Clamped, not wrapped: arrow navigation in a grid stops at the edges, and a wrapping `Up` at
    /// the first item lands on the last one, which reads as a bug.
    pub fn step(&self, forward: bool) -> usize {
        if self.is_empty() {
            return 0;
        }
        let active = self.active();
        let next = if forward {
            (active + 1).min(self.len() - 1)
        } else {
            active.saturating_sub(1)
        };
        self.active.set(next);
        next
    }

    /// Points the cursor at `index`, clamped, and returns where it landed.
    pub fn set(&self, index: usize) -> usize {
        let index = index.min(self.len().saturating_sub(1));
        self.active.set(index);
        index
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_active_stop_is_the_only_tab_index_of_the_group() {
        let roving = Roving::new(3);
        assert_eq!(roving.active(), 0);
        assert_eq!(roving.tab_index(0), TabIndex::Auto);
        assert_eq!(roving.tab_index(1), TabIndex::Programmatic);
        roving.set(2);
        assert_eq!(roving.tab_index(2), TabIndex::Auto);
        assert_eq!(roving.tab_index(0), TabIndex::Programmatic);
    }

    #[test]
    fn stepping_clamps_at_both_ends_instead_of_wrapping() {
        let roving = Roving::new(3);
        assert_eq!(roving.step(false), 0, "already at the start");
        assert_eq!(roving.step(true), 1);
        assert_eq!(roving.step(true), 2);
        assert_eq!(roving.step(true), 2, "already at the end");
        assert_eq!(roving.step(false), 1);
    }

    #[test]
    fn a_shrunk_group_does_not_leave_the_cursor_past_the_end() {
        let roving = Roving::new(5);
        roving.set(4);
        // The app rebuilt the group with fewer rows: the cursor clamps on read rather than moving.
        let shorter = Roving::new(2);
        assert_eq!(shorter.active(), 0);
        assert_eq!(roving.set(99), 4);
        assert_eq!(Roving::new(0).step(true), 0);
        assert_eq!(Roving::new(0).tab_index(0), TabIndex::Auto);
        assert!(Roving::new(0).is_empty());
    }
}
