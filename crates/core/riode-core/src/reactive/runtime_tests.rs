// Responsibility: Regression tests for reactive runtime invalidation behavior.

use super::computed::Computed;
use super::effect::Effect;
use super::signal::Signal;
use super::observer::Observer;
use super::runtime::ObserverGuard;
use super::hooks::{use_signal, Cx};
use super::{ambient_guard, ReactiveRuntime};
use super::batch::batch;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

struct ReentrantDrop(Rc<RefCell<ReactiveRuntime>>);

impl Drop for ReentrantDrop {
    fn drop(&mut self) {
        assert!(
            self.0.try_borrow_mut().is_ok(),
            "hook teardown must run after releasing the runtime borrow"
        );
    }
}

#[test]
fn clearing_hook_state_drops_cells_after_releasing_runtime_borrow() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let scope = super::scope_identity::ScopeIdentity::named("mounted");
    runtime.borrow_mut().hook_states.insert(
        scope,
        vec![Some(super::slot::SlotEntry::new(
            Rc::new(ReentrantDrop(Rc::clone(&runtime))),
            "ReentrantDrop",
            None,
        ))],
    );

    let retired = runtime.borrow_mut().clear_hook_state();
    assert_eq!(retired.len(), 1);
    drop(retired);
}

#[test]
fn purged_geometry_watch_can_be_removed() {
    let mut runtime = ReactiveRuntime::new();
    runtime.watch_geometry(0x0001_0002);
    assert_eq!(runtime.watched_geometry(), vec![0x0001_0002]);

    runtime.unwatch_geometry(0x0001_0002);

    assert!(runtime.watched_geometry().is_empty());
}

#[test]
fn effect_reachable_through_signal_and_computed_runs_once() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let source = Signal::new(Rc::clone(&runtime), 1_u32);
    let derived_source = source;
    let doubled = Computed::new(Rc::clone(&runtime), move || derived_source.get() * 2);
    let runs = Rc::new(Cell::new(0));
    let observed_source = source;
    let observed_derived = doubled.clone();
    let effect_runs = Rc::clone(&runs);
    let _effect = Effect::new(Rc::clone(&runtime), move || {
        let _ = observed_source.get();
        let _ = observed_derived.get();
        effect_runs.set(effect_runs.get() + 1);
    });

    assert_eq!(runs.get(), 1);
    source.set(2);
    assert_eq!(runs.get(), 2);
}

#[test]
fn effect_writes_during_batch_flush_are_invalidated_immediately() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let source = Signal::new(Rc::clone(&runtime), 0_u32);
    let derived = Signal::new(Rc::clone(&runtime), 0_u32);
    let input = source;
    let output = derived;
    let _effect = Effect::new(Rc::clone(&runtime), move || output.set(input.get() + 1));

    batch(&runtime, || source.set(4));

    assert_eq!(derived.get(), 5);
}

#[test]
fn disposing_a_signal_unlinks_it_from_live_reader_indexes() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let source = Signal::new(Rc::clone(&runtime), 7_u32);
    let read = source;
    let _effect = Effect::new(Rc::clone(&runtime), move || {
        let _ = read.get();
    });
    let id = source.id();

    runtime.borrow_mut().dispose_signal(id);

    let runtime = runtime.borrow();
    assert!(runtime
        .effect_sources
        .values()
        .all(|sources| !sources.contains(&id)));
    assert!(runtime
        .computed_sources
        .values()
        .all(|sources| !sources.contains(&id)));
}

#[test]
fn panicking_effect_and_computed_restore_the_observer_stack() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let effect_runtime = Rc::clone(&runtime);
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        Effect::new(effect_runtime, || panic!("effect failure"));
    }))
    .is_err());
    assert_eq!(runtime.borrow().observer_depth(), 0);

    let computed_runtime = Rc::clone(&runtime);
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        Computed::new(computed_runtime, || -> u32 { panic!("computed failure") });
    }))
    .is_err());
    assert_eq!(runtime.borrow().observer_depth(), 0);
}

/// The observer stack is released even when the runtime is borrowed at the
/// moment the guard drops — the shape a panic leaves behind, where the frame
/// that still holds the borrow unwinds after the guard does.
///
/// Releasing through the runtime itself (the version this replaces) bails out
/// when the borrow is busy and silently keeps the stale observer, which is how a
/// defect ends up hidden in another defect's aftermath.
#[test]
fn the_observer_stack_is_released_while_the_runtime_is_borrowed() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let guard = ObserverGuard::push(&runtime, Observer::Effect(crate::reactive::id::SubscriberId(1)));
    assert_eq!(runtime.borrow().observer_depth(), 1);

    {
        let _held = runtime.borrow();
        drop(guard);
    }

    assert_eq!(runtime.borrow().observer_depth(), 0);
}

#[test]
fn deferred_computed_disposals_are_drained_after_runtime_borrows_end() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let computed = Computed::new(Rc::clone(&runtime), || 1_u32);
    let id = computed.id();

    let borrowed_runtime = runtime.borrow_mut();
    drop(computed);
    drop(borrowed_runtime);
    super::deferred::drain_deferred_disposals();

    assert!(!runtime.borrow().computed_recompute.contains_key(&id));
}

#[test]
fn fallback_observer_disposal_removes_empty_signal_buckets() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let signal = Signal::new(Rc::clone(&runtime), 1_u32);
    let signal_id = signal.id();
    let effect = super::SubscriberId(101);
    let subscriber = super::SubscriberId(102);
    {
        let mut runtime = runtime.borrow_mut();
        runtime
            .subscribers
            .entry(signal_id)
            .or_default()
            .insert(Observer::Effect(effect));
        runtime
            .subscribers
            .entry(signal_id)
            .or_default()
            .insert(Observer::Subscriber(subscriber));
        runtime.dispose_effect(effect);
        assert!(runtime.subscribers.contains_key(&signal_id));
        runtime.dispose_subscriber(subscriber);
    }
    assert!(!runtime.borrow().subscribers.contains_key(&signal_id));
}

/// A build that is swept takes the signal slots it allocated with it.
///
/// Plain signals are `Copy` handles, so no drop ever runs for them: disposal is a
/// rule about ownership, not something a value can do for itself. The rule is the
/// one the effects and listeners already use — tag the registration with the build
/// that made it, sweep it when that build is superseded or unstable. Without it,
/// every rebuild of an unmounted component leaves its values behind and the
/// runtime's table grows for its whole life.
#[test]
fn a_swept_build_takes_its_signal_slots_with_it() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let rebuilt = rustc_hash::FxHashSet::default();

    let build = || {
        runtime.borrow_mut().begin_build_window();
        // An anonymous scope is never recallable, so its build is always swept:
        // that is the unmount shape, not the reload one.
        cx.enter(|| {
            let signal = use_signal(0u32);
            signal.set(1);
        });
        runtime.borrow_mut().close_rebuilt_window(&rebuilt);
    };

    build();
    assert_eq!(runtime.borrow().live_signals(), 1, "the first build's slot is live");

    build();
    assert_eq!(
        runtime.borrow().live_signals(),
        1,
        "the second build replaces the first rather than adding to it"
    );
}

/// A committed reload must not take the state a retained instance just recalled.
///
/// The reload shape, in order: a build window opens, every live instance rebuilds and recalls its
/// hook state, and the commit then sweeps older-tagged registrations. A handle filed by the first
/// build and recalled by the second is *older-tagged and still in use* — the one combination the
/// sweep cannot treat as garbage. Before the recall re-owned it, the sweep disposed it at the end
/// of that same build and the next read panicked on a stale id.
#[test]
fn a_commit_keeps_the_state_a_retained_instance_recalled() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let mount = || {
        runtime.borrow_mut().begin_build_window();
        let handle = cx.enter_keyed("retained", || use_signal(0u32));
        runtime.borrow_mut().end_build_window(true);
        handle
    };

    let first = mount();
    assert_eq!(runtime.borrow().live_signals(), 1, "one slot, filed by the mount");

    // The reload: same instance, same hook slot, so `use_signal` recalls rather than allocates.
    let recalled = mount();
    assert_eq!(
        recalled.id(),
        first.id(),
        "a rebuild of the same instance keeps the handle it filed"
    );
    recalled.set(7);
    assert_eq!(
        recalled.get(),
        7,
        "the recalled slot is live after the commit that swept its generation"
    );
}

/// The same rule for a hook whose state is a *cell* of signals rather than a signal.
///
/// `Animated` files a target, an output and a follower; the next build recalls the cell and
/// allocates nothing. A sweep that judged by generation alone disposed those slots from under it,
/// and the animation's next read panicked — the same reload crash as the raw-signal hooks, one
/// hook type over. Hook state is the liveness record: a signal is garbage when its instance's
/// hook state is gone, not when its generation is older.
#[test]
fn a_commit_keeps_the_signals_inside_a_recalled_cell() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let mount = || {
        runtime.borrow_mut().begin_build_window();
        let animated = cx.enter_keyed("animated", || {
            crate::anim::Transition::instant().animate(0.0)
        });
        runtime.borrow_mut().end_build_window(true);
        animated
    };

    let first = mount();
    first.set(1.0);
    // The reload: the instance recalls its cell, so nothing is allocated for it.
    let recalled = mount();
    recalled.set(3.0);
    recalled.jump_to(4.0);
    assert_eq!(
        recalled.get(),
        4.0,
        "the cell's signals are live after the commit that swept their generation"
    );
    assert_eq!(first.get(), 4.0, "and the recalled cell is the one that was filed");
}

/// The host is woken once per dirty transition, not once per dirty subscriber.
///
/// `on_dirty` reaches the window: a wake queues an event for the loop. Firing it per subscriber
/// meant a frame that dirtied four thousand rows enqueued four thousand wakes before drawing
/// anything, which measured as most of the tick advance at that size. The counter is the contract —
/// one wake per transition, and the two transitions a drain does *not* cover (a fresh write after a
/// drain, and a requeue) each get their own.
#[test]
fn a_write_wakes_the_host_once_however_many_subscribers_it_dirties() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::default()));
    let wakes = Rc::new(Cell::new(0u32));
    let counter = Rc::clone(&wakes);
    runtime
        .borrow_mut()
        .set_on_dirty(move || counter.set(counter.get() + 1));

    for index in 0..500 {
        runtime
            .borrow_mut()
            .notify_subscriber(super::id::SubscriberId(index));
    }
    assert_eq!(
        wakes.get(),
        1,
        "five hundred subscribers dirtied by one write are one frame's worth of work"
    );

    // The drain takes the set, so the next write is a new idle→dirty transition and must wake.
    let drained = runtime.borrow_mut().drain_dirty_subscribers();
    assert_eq!(drained.len(), 500);
    runtime
        .borrow_mut()
        .notify_subscriber(super::id::SubscriberId(0));
    assert_eq!(wakes.get(), 2, "work after a drain asks for its own frame");

    // A requeue is a drain admitting it owes another pass. It leaves the set non-empty, so the
    // idle→dirty transition can never fire for it — the wake has to come from the requeue itself,
    // or a subscriber sits in a set nobody was woken for.
    runtime.borrow_mut().requeue_dirty_subscribers(drained);
    assert_eq!(wakes.get(), 3, "a requeued batch asks for the frame it still owes");
}

/// The edge a shared source holds is one per reader, however many times the reader reads it.
///
/// Registration used to answer "already here?" by walking the readers already registered, so a page
/// of N bound rows reading one clock paid N²/2 comparisons in the drain every frame — the one
/// structure in the drain that grows with the reader count, and the growth `frame.drain_ns` showed.
/// This pins both halves of the answer: one edge per reader, and a repeat within one evaluation is
/// not a second edge.
#[test]
fn a_shared_signal_holds_one_edge_per_reader_and_no_more() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let clock = Signal::new(Rc::clone(&runtime), 7i32);
    for index in 0..64 {
        let _guard = ObserverGuard::push(&runtime, Observer::Subscriber(super::id::SubscriberId(index)));
        runtime.borrow_mut().track_read(clock.id());
        runtime.borrow_mut().track_read(clock.id());
    }
    let census = runtime.borrow().census();
    assert_eq!(census.observer_links, 64);
    assert_eq!(
        census.effect_links, 64,
        "the reverse index disposal walks holds the same edges"
    );
}

/// An effect whose `Drop` runs under the runtime's own borrow is retired, not a panic.
///
/// An effect lives inside its hook cell, and the sweep that drops the cell holds the borrow it needs
/// to edit the hook table — so `Effect::drop` asking for one used to panic with `RefCell already
/// borrowed` on the first hot reload that retired a component with an effect. The disposal is queued
/// beside every other deferred handle instead (`reactive::deferred`), and the next drain is the door
/// that takes it. Asserted both ways: the effect is still registered right after the drop (nothing
/// could touch the tables), and gone after the drain.
#[test]
fn dropping_an_effect_under_a_runtime_borrow_queues_it_for_the_next_drain() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let source = Signal::new(Rc::clone(&runtime), 0_u32);
    let effect = Effect::new(Rc::clone(&runtime), move || {
        source.get();
    });
    let id = effect.id();
    assert!(runtime.borrow().effects.contains_key(&id));

    {
        let _held = runtime.borrow_mut();
        drop(effect);
    }

    assert!(
        runtime.borrow().effects.contains_key(&id),
        "a disposal cannot edit the tables it could not borrow"
    );
    super::deferred::drain_deferred_disposals();
    assert!(
        !runtime.borrow().effects.contains_key(&id),
        "the next drain pass is the door the queue was waiting for"
    );
}
