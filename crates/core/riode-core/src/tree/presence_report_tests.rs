// Responsibility: Proof that a run in flight is readable from outside it — which phase, timed by what,
// how long is left, and whether the replacement is waiting — because that is what the inspector shows.

//! The failure this closes is diagnostic rather than visual: a departure that is slow and one that has
//! hung look identical on screen, so the reader who needs to tell them apart is looking at a panel.
//! Every field below is copied off the run the engine already holds, which is why the assertions are
//! about *numbers* and not about the presence of a call.

use super::*;
use crate::dsl::presence::{Arrival, Departure, ExitCompletion, ExitDeclaration};
use crate::dsl::presence_exit::{Base, ExitRun};
use crate::reactive::signal::Signal;
use crate::reactive::ReactiveRuntime;
use crate::tree::{LayoutNode, TreeArena};
use std::cell::RefCell;
use std::rc::Rc;

/// A clock pair a hook would have filed, detached so nothing sweeps it mid-test.
fn clock() -> (Signal<f32>, Signal<bool>) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    (
        Signal::detached(Rc::clone(&runtime), 0.0_f32),
        Signal::detached(runtime, false),
    )
}

/// A tree with one child node, and the ids a test reads.
fn node() -> (TreeArena, NodeId) {
    let mut arena = TreeArena::new();
    let mut node = LayoutNode::default();
    node.resolved_rect = crate::foundation::ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(40.0)
        .height(20.0)
        .build();
    let id = arena.insert(node);
    (arena, id)
}

/// A box at rest says nothing: an inspector that reported `settled` on every hover would train a
/// reader to ignore the line.
#[test]
fn a_node_at_rest_has_nothing_pending() {
    let (arena, id) = node();
    assert_eq!(arena.pending_presence(id), None);
}

/// A hook-timed departure: the phase, the kind, and the time left off the clock it was given.
#[test]
fn a_clock_departure_reports_its_kind_and_its_remaining_time() {
    let (mut arena, id) = node();
    let (progress, done) = clock();
    let departure = Departure {
        completion: ExitCompletion::Duration(0.4),
        blocks: false,
        progress,
        done,
    };
    arena.begin_leave(id, ExitRun::clock(0.4, Base::default(), departure));

    let pending = arena.pending_presence(id).expect("the box is leaving");
    assert_eq!(pending.phase, PresencePhase::Leaving);
    assert_eq!(pending.completion, PresenceCompletion::Clock);
    assert!(!pending.blocks);
    assert!(
        (pending.remaining - 0.4).abs() < 1e-4,
        "nothing has advanced yet: {}",
        pending.remaining
    );

    // Half the run later, half the time is left — the number a reader is looking for.
    arena.advance_leaving(id, 0.2);
    let later = arena.pending_presence(id).expect("still leaving");
    assert!(
        (later.remaining - 0.2).abs() < 1e-3,
        "half of 0.4 s spent: {}",
        later.remaining
    );
}

/// A blocking departure says so, because that is the branch a reader is waiting on.
#[test]
fn a_blocking_departure_reports_that_the_swap_is_waiting() {
    let (mut arena, id) = node();
    let (progress, done) = clock();
    let departure = Departure {
        completion: ExitCompletion::Duration(0.2),
        blocks: true,
        progress,
        done,
    };
    arena.begin_leave(id, ExitRun::clock(0.2, Base::default(), departure));
    assert!(arena.pending_presence(id).expect("leaving").blocks);
}

/// An `exit=` declaration is the other kind: axes, with the slowest one as the length.
#[test]
fn an_axes_declaration_reports_the_axes_kind() {
    let (mut arena, id) = node();
    let declaration = ExitDeclaration::parse("opacity 0 y -20", crate::anim::Transition::ease(0.3))
        .expect("a declaration parses");
    let run = ExitRun::start(declaration.transition, declaration.targets, Base::default());
    arena.begin_leave(id, run);

    let pending = arena.pending_presence(id).expect("the box is leaving");
    assert_eq!(pending.completion, PresenceCompletion::Axes);
    assert!(
        (pending.remaining - 0.3).abs() < 1e-3,
        "the slowest axis is the length: {}",
        pending.remaining
    );
}

/// An arrival is the same question the other way, and it is never blocking.
#[test]
fn an_arrival_reports_the_entering_phase() {
    let (mut arena, id) = node();
    let (progress, done) = clock();
    let arrival = Arrival {
        completion: ExitCompletion::Duration(0.25),
        progress,
        done,
    };
    arena.begin_enter(id, ExitRun::clock_entered(0.25, Base::default(), arrival));

    let pending = arena.pending_presence(id).expect("the box is arriving");
    assert_eq!(pending.phase, PresencePhase::Entering);
    assert!(!pending.blocks, "an arrival never holds a swap back");
}
