// Responsibility: Probes for what an effect listens to — a dependency set is what the last run read,
// not everything the effect has ever read.

use super::effect::Effect;
use super::{ambient_guard, ReactiveRuntime};
use super::signal::Signal;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A15: an effect that takes a different branch stops listening to the branch it left.
///
/// The dependency set used to accumulate: `track_read` added the reader to every signal it touched and
/// nothing removed it, so after one run down the `else` arm the effect stayed subscribed to that arm's
/// signal forever. Every later write to it re-ran an effect that no longer reads it — the difference
/// between a scheduler that can estimate its work and one whose work only grows.
#[test]
fn an_effect_stops_listening_to_the_branch_it_left() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let leftward = Signal::new(Rc::clone(&runtime), false);
    let then = Signal::new(Rc::clone(&runtime), 1_u32);
    let now = Signal::new(Rc::clone(&runtime), 2_u32);
    let runs = Rc::new(Cell::new(0_u32));

    let (branch, was, is, counted) = (leftward, then, now, Rc::clone(&runs));
    let _effect = Effect::new(Rc::clone(&runtime), move || {
        // One read per branch: which signal the effect depends on is decided at run time.
        let _ = if branch.get() { was.get() } else { is.get() };
        counted.set(counted.get() + 1);
    });
    assert_eq!(runs.get(), 1, "the effect body must run once when it is created");

    // Crossing the branch re-runs it, and the run now reads the *other* signal.
    leftward.set(true);
    assert_eq!(runs.get(), 2, "the branch flag is the dependency that moved");

    // The abandoned branch is not a dependency any more: writing it must not re-run the effect. The
    // flag reads `then` on the true arm, so the *other* signal is the one the effect left behind.
    now.set(3);
    assert_eq!(
        runs.get(),
        2,
        "a write to the branch the effect left re-ran it — the dependency set only grew"
    );

    // The arm it took still is one.
    then.set(7);
    assert_eq!(runs.get(), 3, "the signal the effect does read stopped being a dependency");
}

/// The same rule from the other side: a set that is dropped and rebuilt must not lose a *live* read.
///
/// An effect that reads one signal and writes another is the shape a scheduler breaks first — if
/// resetting the set dropped the read it had just taken, the effect would settle once and then go
/// silent.
#[test]
fn resetting_the_set_keeps_the_reads_the_run_takes() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let source = Signal::new(Rc::clone(&runtime), 1_i32);
    let mirror = Signal::new(Rc::clone(&runtime), 0_i32);
    let runs = Rc::new(Cell::new(0_u32));

    let (input, output, counted) = (source, mirror, Rc::clone(&runs));
    let _effect = Effect::new(Rc::clone(&runtime), move || {
        output.set(input.get() + 1);
        counted.set(counted.get() + 1);
    });
    assert_eq!(mirror.get(), 2);

    for next in 2..5_i32 {
        source.set(next);
        assert_eq!(mirror.get(), next + 1, "the effect lost its own input after re-running");
    }
    assert_eq!(runs.get(), 4, "the effect must run once per input write");

    // And the abandoned-read accounting does not leak the other way: nothing else re-runs it.
    mirror.set(100);
    assert_eq!(runs.get(), 4, "an effect re-ran on a signal it writes rather than reads");
}
