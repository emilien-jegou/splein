// Responsibility: Proof that the key index answers for the node that claimed a key, and says so when
// two nodes claim one.

//! The index is what `engine.rect(key)` and the node query read, so a second claimant winning is not
//! a cosmetic detail: the first node loses its name while staying live, and every lookup starts
//! naming a node the caller never addressed. Nothing reported it — a silently re-pointed name is
//! indistinguishable from a working one until something draws in the wrong place.

use super::super::foundation::Key;
use super::super::tree::{LayoutNode, NodeKind, TreeArena};

#[test]
fn a_second_claimant_does_not_take_a_live_elements_key() {
    let mut arena = TreeArena::new();
    let first = arena.insert(LayoutNode::new(NodeKind::Group));
    let second = arena.insert(LayoutNode::new(NodeKind::Group));
    let key = Key::from("save");

    arena.bind_key(Some(key.clone()), first);
    arena.bind_key(Some(key.clone()), second);

    assert_eq!(
        arena.node_for_key(&key),
        Some(first),
        "the first claimant keeps the name"
    );
    assert_eq!(
        arena.get(second).key(),
        Some(&key),
        "and the second still carries its own key — reconciliation diffs siblings by it"
    );
}

#[test]
fn a_rekeyed_element_releases_the_name_it_had() {
    let mut arena = TreeArena::new();
    let node = arena.insert(LayoutNode::new(NodeKind::Group));
    let before = Key::from("before");
    let after = Key::from("after");

    arena.bind_key(Some(before.clone()), node);
    arena.bind_key(Some(after.clone()), node);

    assert_eq!(arena.node_for_key(&before), None, "the old name is free");
    assert_eq!(arena.node_for_key(&after), Some(node));
}

#[test]
fn a_released_name_can_be_claimed_again() {
    let mut arena = TreeArena::new();
    let gone = arena.insert(LayoutNode::new(NodeKind::Group));
    let kept = arena.insert(LayoutNode::new(NodeKind::Group));
    let key = Key::from("row-7");

    arena.bind_key(Some(key.clone()), gone);
    arena.bind_key(None, gone);
    arena.bind_key(Some(key.clone()), kept);

    assert_eq!(
        arena.node_for_key(&key),
        Some(kept),
        "a node that released its key does not hold the name hostage"
    );
}
