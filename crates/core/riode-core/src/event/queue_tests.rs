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

    let queue = arena.event_queue();
    emit_from(&queue, child, Ping(7));
    assert_eq!(heard.get(), 0, "an emission is queued, not delivered on the spot");
    assert!(drain(&arena), "the drain reports that it delivered something");
    assert_eq!(heard.get(), 7, "and the parent saw the payload");

    assert!(!drain(&arena), "the queue is empty afterwards");
}

#[test]
fn an_emission_with_no_listener_anywhere_is_harmless() {
    let (arena, _, child) = tree();
    let queue = arena.event_queue();
    emit_from(&queue, child, Ping(1));
    assert!(drain(&arena), "it was delivered to nobody in particular");
}

#[test]
fn colliding_node_ids_are_confined_to_their_arena_queue() {
    let (mut first, first_root, first_child) = tree();
    let (mut second, second_root, second_child) = tree();
    assert_eq!(first_child, second_child, "the arenas deliberately collide");

    let first_heard = Rc::new(Cell::new(0));
    let second_heard = Rc::new(Cell::new(0));
    let first_listeners = TypedListeners::default();
    first_listeners.on::<Ping>({
        let heard = Rc::clone(&first_heard);
        move |ping: &Ping| {
            heard.set(ping.0);
            Propagation::Bubble
        }
    });
    let second_listeners = TypedListeners::default();
    second_listeners.on::<Ping>({
        let heard = Rc::clone(&second_heard);
        move |ping: &Ping| {
            heard.set(ping.0);
            Propagation::Bubble
        }
    });
    first.get_mut(first_root).state.input.typed = first_listeners;
    second.get_mut(second_root).state.input.typed = second_listeners;

    let first_queue = first.event_queue();
    emit_from(&first_queue, first_child, Ping(7));
    assert!(!drain(&second));
    assert_eq!(second_heard.get(), 0);

    drop(first);
    assert!(!drain(&second));
    assert_eq!(second_heard.get(), 0);
    assert!(!first_queue.emit(first_child, Ping(8)), "a dropped owner closes its queue");
}
