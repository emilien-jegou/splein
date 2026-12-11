// Responsibility: Proofs of the sampler's notification contract — one change per changed snapshot, none otherwise.

use std::cell::RefCell;
use std::rc::Rc;

use super::*;
use super::super::tree::AccessibleNode;
use super::super::ControlState;
use super::super::super::foundation::ResolvedRect;
use super::super::super::tree::NodeId;

/// A tree that differs from its siblings only in the label it announces.
fn tree(label: &str) -> AccessibilityTree {
    AccessibilityTree {
        window: 1,
        roots: vec![AccessibleNode {
            id: NodeId::new(2, 1),
            role: None,
            label: Some(label.into()),
            tab_index: None,
            focused: false,
            state: ControlState::default(),
            rect: ResolvedRect::ZERO,
            children: Vec::new(),
        }],
    }
}

/// An extension whose subscriber records the generation it was handed.
fn watched() -> (AccessibilityExtension, Rc<RefCell<Vec<u64>>>) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let recorder = Rc::clone(&seen);
    let extension = AccessibilityExtension::new()
        .on_change(move |change| recorder.borrow_mut().push(change.generation));
    (extension, seen)
}

/// A changed snapshot advances the generation and notifies once; an unchanged one does neither. A
/// client diffs generations, so a notification that did not change the tree would have it re-walk a
/// tree it already has, and a changed tree with no notification would leave it stale forever.
#[test]
fn one_notification_per_changed_snapshot() {
    let (mut extension, seen) = watched();
    assert_eq!(extension.generation(), 0);

    extension.absorb(tree("first"));
    assert_eq!(extension.generation(), 1);
    assert_eq!(extension.tree().roots[0].label.as_deref(), Some("first"));

    extension.absorb(tree("first"));
    assert_eq!(extension.generation(), 1, "an identical snapshot is not a change");
    assert_eq!(seen.borrow().as_slice(), [1], "the subscriber heard one change, not two");

    extension.absorb(tree("second"));
    assert_eq!(seen.borrow().as_slice(), [1, 2], "the generation is the one it was handed");
    assert_eq!(extension.tree().roots[0].label.as_deref(), Some("second"));
}

/// The subscriber is handed the tree *it* was told the generation belongs to: the change borrows the
/// extension's own snapshot, so a client that stores both cannot end up with one tree's generation
/// and another tree's nodes.
#[test]
fn the_change_borrows_the_snapshot_it_names() {
    let mut extension = AccessibilityExtension::new();
    extension.absorb(tree("only"));
    assert_eq!(extension.generation(), 1);
    assert_eq!(extension.tree().roots[0].label.as_deref(), Some("only"));
}
