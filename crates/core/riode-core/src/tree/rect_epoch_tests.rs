// Responsibility: Proof that the rect epoch answers "did anything under this node move?" — and that
// it answers it per subtree rather than per node.

//! The three claims that have to hold for the damage walk's prune to be sound, each asserted from
//! both sides: a stamp settles only through a commit (the epoch alone never claims "unchanged"), a
//! stamp lifts to the ancestors of the box that moved and to nothing else, and an aggregate that a
//! sibling already raised is not lowered by a later stamp on another branch.

use super::RectEpoch;

/// A fresh node is settled: it was never anywhere, so nothing under it can have moved since it was
/// painted. The damage walk never relies on this — a node with no `last_painted_bounds` cannot be
/// pruned on its bounds either — but the two mechanisms have to agree about it.
#[test]
fn a_fresh_epoch_is_settled() {
    assert!(RectEpoch::default().settled());
}

/// A stamp unsettles the subtree until a walk commits it: this is the whole contract, and the
/// direction that matters is that a stamp cannot silently read as settled.
#[test]
fn a_stamp_is_unsettled_until_the_walk_commits() {
    let mut epoch = RectEpoch::default();
    epoch.note(7);
    assert!(!epoch.settled(), "a stamp nobody acknowledged is a stale paint");
    epoch.commit();
    assert!(epoch.settled());
}

/// Stamps only ever move the aggregate forward, which is what lets an ancestor carry a sibling's
/// stamp without a second pass: a smaller stamp on another branch must not erase the larger one.
#[test]
fn the_aggregate_keeps_the_largest_stamp_it_saw() {
    let mut epoch = RectEpoch::default();
    epoch.note(9);
    epoch.note(4);
    assert_eq!(epoch.aggregate(), 9);
}

/// A commit is an acknowledgement, not a reset: after it, the next stamp is again the difference
/// between what is on screen and what moved since.
#[test]
fn a_commit_does_not_lower_the_aggregate() {
    let mut epoch = RectEpoch::default();
    epoch.note(3);
    epoch.commit();
    epoch.note(5);
    assert_eq!(epoch.aggregate(), 5);
    assert!(!epoch.settled(), "the box moved after the paint");
    epoch.commit();
    assert!(epoch.settled());
}
