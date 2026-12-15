// Responsibility: Proof that a deferred event belongs to the engine that queued it — two engines on
// one thread, colliding node ids, and no delivery across the boundary.

//! A01 said the pending event queue was thread-local: entries carry only `(NodeId, payload, TypeId)`
//! and a `NodeId` carries no arena identity, so whichever engine drained first would deliver
//! another engine's event through its own tree — or drop it. The correction it asked for is "own the
//! queue in the engine/session", which is what `TreeArena::event_queue` is: the queue an
//! `ElementRef::emit` reaches is the one bound to *its* element, so draining is the owner's act and
//! nothing else can take the entries.
//!
//! What this pins is the scenario the finding described, run as written: two engines built from the
//! same tree (so their nodes share index and generation), an event queued from one, and the *other*
//! engine's frame reaching the queue first. Nothing may cross, and the emitter's own frame must
//! still deliver.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::flip::use_ref;
use riode_core::dsl::{Element, ElementRef, IntoElement};
use riode_core::input::Propagation;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_macros::component;
use riode_primitives_macros::view;

mod probe {
    use super::*;

    /// An event no other part of the tree knows about: only a `Listener` subscribed to `Ping` can
    /// observe one, so anything in the log was delivered by a listener.
    pub(super) struct Ping(pub &'static str);

    thread_local! {
        /// `(engine that listened, what it heard)`, in delivery order.
        pub(super) static LOG: RefCell<Vec<(&'static str, &'static str)>> = const { RefCell::new(Vec::new()) };
    }

    /// Records every `Ping` that reaches it, and hands its handle out so the test can emit.
    #[component]
    pub(super) fn Listener(
        engine_tag: &'static str,
        handles: Rc<RefCell<Vec<ElementRef>>>,
    ) -> impl IntoElement {
        let me = use_ref();
        me.on::<Ping>(move |event: &Ping| {
            LOG.with(|log| log.borrow_mut().push((engine_tag, event.0)));
            Propagation::Stop
        });
        handles.borrow_mut().push(me.clone());
        view! { <g ref={me} w=40.0 h=20.0 fill=0x223322 /> }
    }
}

use probe::{ListenerProps, Ping, LOG};

/// One engine over the same tree shape, its frame already stepped once so the listener is bound.
fn engine(tag: &'static str) -> (Engine, ElementRef, Rc<RefCell<ReactiveRuntime>>) {
    let handles: Rc<RefCell<Vec<ElementRef>>> = Rc::new(RefCell::new(Vec::new()));
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        view! {
            <col w=100.0 h=60.0>
                <Listener engine-tag={tag} handles={Rc::clone(&handles)} />
            </col>
        }
        .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(100)
        .height(60)
        .call();
    runtime.borrow_mut().end_build_window(true);
    // One frame so the ref binds: an unbound handle has nowhere to emit from.
    engine.advance(1.0 / 60.0);
    engine.frame();
    let handle = handles
        .borrow()
        .first()
        .cloned()
        .expect("the listener bound its handle");
    (engine, handle, runtime)
}

fn heard() -> Vec<(&'static str, &'static str)> {
    LOG.with(|log| log.borrow().clone())
}

#[test]
fn an_event_queued_by_one_engine_is_never_delivered_by_another() {
    LOG.with(|log| log.borrow_mut().clear());
    let (mut first, first_handle, first_runtime) = engine("first");
    let (mut second, _second_handle, second_runtime) = engine("second");
    assert!(
        heard().is_empty(),
        "a frame delivered an event nobody queued"
    );

    // Queue an event from the first engine's element, and give the *other* engine the first frame.
    assert!(
        first_handle.emit(Ping("hello")),
        "a bound handle must queue"
    );
    second.advance(1.0 / 60.0);
    second.frame();
    assert!(
        heard().is_empty(),
        "the second engine drained the first engine's queue: {:?}",
        heard()
    );

    // The emitter's own frame delivers it, once.
    first.advance(1.0 / 60.0);
    first.frame();
    assert_eq!(
        heard(),
        vec![("first", "hello")],
        "the owner's frame did not deliver its own event"
    );

    // A second drain finds nothing: the queue was taken, not copied.
    first.advance(1.0 / 60.0);
    first.frame();
    assert_eq!(heard().len(), 1, "the same event was delivered twice");

    drop(first);
    drop(first_runtime);
    let _ = (second, second_runtime);
}

#[test]
fn an_event_queued_under_a_dropped_engine_dies_with_it() {
    LOG.with(|log| log.borrow_mut().clear());
    let (first, first_handle, first_runtime) = engine("first");
    let (mut second, second_handle, second_runtime) = engine("second");

    assert!(first_handle.emit(Ping("last words")));
    // The engine that queued it goes away before any frame drains.
    drop(first_handle);
    drop(first);
    drop(first_runtime);

    second.advance(1.0 / 60.0);
    second.frame();
    assert!(
        heard().is_empty(),
        "a dropped engine's event surfaced in another engine: {:?}",
        heard()
    );

    // And the surviving engine still delivers its own.
    assert!(second_handle.emit(Ping("mine")));
    second.advance(1.0 / 60.0);
    second.frame();
    assert_eq!(heard(), vec![("second", "mine")]);
    let _ = second_runtime;
}
