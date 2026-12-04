// Responsibility: Proof that a typed event walks the parent chain and only the parent chain, per type,
// and that a listener may claim it.

use super::*;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone)]
struct TaskEvent {
    name: &'static str,
}

/// A second type, to prove the registry is keyed and not a broadcast.
#[derive(Clone)]
struct OtherEvent;

/// root -> mid -> leaf, plus `aside`: a sibling branch nobody should hear through.
fn chain() -> (TreeArena, NodeId, NodeId, NodeId, NodeId) {
    let mut arena = TreeArena::default();
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let mid = arena.insert(LayoutNode::new(NodeKind::Group));
    let leaf = arena.insert(LayoutNode::new(NodeKind::Group));
    let aside = arena.insert(LayoutNode::new(NodeKind::Group));
    arena.set_children(mid, vec![leaf]);
    arena.set_children(root, vec![mid, aside]);
    (arena, root, mid, leaf, aside)
}

/// Gives `id` a listener registry and returns the handle the caller subscribes through.
fn install(arena: &mut TreeArena, id: NodeId) -> TypedListeners {
    let listeners = TypedListeners::default();
    arena.get_mut(id).state.input.typed = listeners.clone();
    listeners
}

fn counter() -> Rc<Cell<u32>> {
    Rc::new(Cell::new(0))
}

#[test]
fn an_event_reaches_every_ancestor() {
    let (mut arena, root, mid, leaf, _) = chain();
    let (at_mid, at_root) = (counter(), counter());
    install(&mut arena, mid).on::<TaskEvent>({
        let at_mid = Rc::clone(&at_mid);
        move |_| {
            at_mid.set(at_mid.get() + 1);
            Propagation::Bubble
        }
    });
    install(&mut arena, root).on::<TaskEvent>({
        let at_root = Rc::clone(&at_root);
        move |_| {
            at_root.set(at_root.get() + 1);
            Propagation::Bubble
        }
    });

    let verdict = dispatch_up(&arena, leaf, &TaskEvent { name: "build" });

    assert_eq!(verdict, Propagation::Bubble, "nobody claimed it");
    assert_eq!(at_mid.get(), 1, "the parent heard it");
    assert_eq!(at_root.get(), 1, "and so did the grandparent");
}

#[test]
fn a_stop_claims_the_event() {
    let (mut arena, root, mid, leaf, _) = chain();
    let (at_mid, at_root) = (counter(), counter());
    install(&mut arena, mid).on::<TaskEvent>({
        let at_mid = Rc::clone(&at_mid);
        move |_| {
            at_mid.set(at_mid.get() + 1);
            Propagation::Stop
        }
    });
    install(&mut arena, root).on::<TaskEvent>({
        let at_root = Rc::clone(&at_root);
        move |_| {
            at_root.set(at_root.get() + 1);
            Propagation::Bubble
        }
    });

    let verdict = dispatch_up(&arena, leaf, &TaskEvent { name: "build" });

    assert_eq!(verdict, Propagation::Stop);
    assert_eq!(at_mid.get(), 1);
    assert_eq!(at_root.get(), 0, "Stop ends the walk: the root never sees it");
}

#[test]
fn a_listener_only_hears_its_own_type() {
    let (mut arena, _, mid, leaf, _) = chain();
    let heard = counter();
    install(&mut arena, mid).on::<TaskEvent>({
        let heard = Rc::clone(&heard);
        move |_| {
            heard.set(heard.get() + 1);
            Propagation::Bubble
        }
    });

    dispatch_up(&arena, leaf, &OtherEvent);
    assert_eq!(heard.get(), 0, "a TaskEvent listener ignores OtherEvent");

    dispatch_up(&arena, leaf, &TaskEvent { name: "build" });
    assert_eq!(heard.get(), 1);
}

#[test]
fn a_sibling_branch_does_not_hear_it() {
    let (mut arena, _, _, leaf, aside) = chain();
    let heard = counter();
    install(&mut arena, aside).on::<TaskEvent>({
        let heard = Rc::clone(&heard);
        move |_| {
            heard.set(heard.get() + 1);
            Propagation::Bubble
        }
    });

    dispatch_up(&arena, leaf, &TaskEvent { name: "build" });
    assert_eq!(heard.get(), 0, "the chain is ancestors, not the whole tree");
}

#[test]
fn the_payload_arrives_intact() {
    let (mut arena, _, _, leaf, _) = chain();
    let seen = Rc::new(std::cell::RefCell::new(String::new()));
    install(&mut arena, leaf).on::<TaskEvent>({
        let seen = Rc::clone(&seen);
        move |e| {
            *seen.borrow_mut() = e.name.to_owned();
            Propagation::Bubble
        }
    });

    dispatch_up(&arena, leaf, &TaskEvent { name: "build" });

    assert_eq!(*seen.borrow(), "build", "the listener reads the event, not a copy of its type");
}

#[test]
fn a_listener_on_the_origin_hears_it_first() {
    let (mut arena, _, _, leaf, _) = chain();
    let order = Rc::new(std::cell::RefCell::new(Vec::new()));
    for (id, tag) in [(leaf, "leaf"), (arena.parent(leaf).unwrap(), "mid")] {
        let order = Rc::clone(&order);
        install(&mut arena, id).on::<TaskEvent>(move |_| {
            order.borrow_mut().push(tag);
            Propagation::Bubble
        });
    }

    dispatch_up(&arena, leaf, &TaskEvent { name: "build" });
    assert_eq!(*order.borrow(), vec!["leaf", "mid"]);
}
