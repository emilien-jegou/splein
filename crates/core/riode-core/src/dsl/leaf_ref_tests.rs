// Responsibility: Proof that `ref=` on a leaf binds its node id *and* installs its typed listeners,
// the two halves that made a leaf ref subscribe into a void.

use super::super::event::dispatch_up;
use super::super::foundation::IntrinsicSize;
use super::super::scene::PaintContext;
use super::super::tree::{MeasureCtx, NodeState, NodeStyle, Primitive};
use super::imports::*;
use super::reconcile_ctx::ReconcileCtx;
use super::*;
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

/// A run with no layout and no paint: this test is about the handle, not the picture.
struct Stub;

impl Primitive for Stub {
    fn measure(
        &self,
        _style: &NodeStyle,
        _state: &mut NodeState,
        _ctx: &MeasureCtx,
    ) -> IntrinsicSize {
        IntrinsicSize::default()
    }
    fn paint(
        &self,
        _style: &NodeStyle,
        _state: &mut NodeState,
        _ctx: &mut PaintContext,
        _bounds: ResolvedRect,
    ) {
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[derive(Clone)]
struct TaskEvent {
    name: &'static str,
}

/// Mounts one leaf bound to `handle` and returns the arena and its id.
fn mount(handle: &ElementRef) -> (Rc<RefCell<ReactiveRuntime>>, TreeArena, NodeId) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let mut arena = TreeArena::default();
    let mut router = SubscriberRouter::new();
    let leaf = PrimitiveDef::new(Stub)
        .bind_ref(handle.clone())
        .into_element();
    let id = {
        let mut ctx = ReconcileCtx::new(&runtime, &mut arena, &mut router);
        leaf.reconcile(&mut ctx, None)
    };
    (runtime, arena, id)
}

#[test]
fn a_bound_leaf_learns_its_node_id() {
    let handle = ElementRef::new(Rc::new(RefCell::new(ReactiveRuntime::new())));
    let (_runtime, _arena, id) = mount(&handle);

    assert!(handle.is_bound(), "the handle knows where it landed");
    assert!(handle.node_id().is_some());
    // The rect read is the other half of the same binding, and it needs a real node id.
    let _ = (id, handle.rect());
}

#[test]
fn a_bound_leaf_installs_the_typed_channel() {
    // The defect this guards: a ref bound to a leaf used to subscribe happily and then never
    // receive, because only groups and surfaces installed the listener table.
    let handle = ElementRef::new(Rc::new(RefCell::new(ReactiveRuntime::new())));
    let stream = handle.subscribe::<TaskEvent>();
    let (_runtime, arena, id) = mount(&handle);

    dispatch_up(&arena, id, &TaskEvent { name: "build" });

    assert_eq!(
        stream.count(),
        1,
        "the leaf's node carries its ref's listeners"
    );
    assert_eq!(stream.latest().expect("delivered").name, "build");
}

#[test]
fn an_unbound_leaf_has_no_typed_channel() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let mut arena = TreeArena::default();
    let mut router = SubscriberRouter::new();
    let leaf = PrimitiveDef::new(Stub).into_element();
    let id = {
        let mut ctx = ReconcileCtx::new(&runtime, &mut arena, &mut router);
        leaf.reconcile(&mut ctx, None)
    };

    assert!(arena.get(id).state.input.typed.is_empty());
}
