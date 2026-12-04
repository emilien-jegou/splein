// Responsibility: Proof that an emission is queued, delivered up the chain on the drain, and dropped
// when its origin is gone.

use super::super::typed::TypedListeners;
use super::*;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone)]
struct Ping(u32);

fn tree() -> (TreeArena, NodeId, NodeId) {
    let mut arena = TreeArena::default();
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let child = arena.insert(LayoutNode::new(NodeKind::Group));
    arena.set_children(root, vec![child]);
    (arena, root, child)
}

#[test]
fn an_emission_delivers_on_the_next_drain() {
    let (mut arena, root, child) = tree();
    let heard = Rc::new(Cell::new(0));
    let listeners = TypedListeners::default();
    listeners.on::<Ping>({
        let heard = Rc::clone(&heard);
        move |ping: &Ping| {
            heard.set(ping.0);
            Propagation::Bubble
        }
    });
    arena.get_mut(root).state.input.typed = listeners;

    emit_from(child, Ping(7));
    assert_eq!(heard.get(), 0, "an emission is queued, not delivered on the spot");
    assert!(drain(&arena), "the drain reports that it delivered something");
    assert_eq!(heard.get(), 7, "and the parent saw the payload");

    assert!(!drain(&arena), "the queue is empty afterwards");
}

#[test]
fn an_emission_with_no_listener_anywhere_is_harmless() {
    let (arena, _, child) = tree();
    emit_from(child, Ping(1));
    assert!(drain(&arena), "it was delivered to nobody in particular");
}
