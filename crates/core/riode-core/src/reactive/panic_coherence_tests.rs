// Responsibility: Probes for panic coherence — a failure in one callback must not take another's state with it.
//
// The frame catches panics at a boundary and schedules a repaint on the way out, which keeps a bad
// frame off the screen. That is a rendering answer, not a restoration: what a panic unwound *through*
// is what decides whether the next frame has anything to work with. These probes are about the
// restoration, not about `frame()` returning.

use super::ambient_guard;
use super::batch::batch;
use super::tick;
use super::runtime::ReactiveRuntime;
use super::ticker::Ticker;
use std::cell::RefCell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

/// Panics once, then counts ticks like any other.
struct PanicOnce {
    armed: Arc<AtomicBool>,
}

impl Ticker for PanicOnce {
    fn advance(&mut self, _dt: f32) -> bool {
        if self.armed.swap(false, Ordering::Relaxed) {
            panic!("ticker panicked");
        }
        true
    }
}

struct Counts {
    ticks: Arc<AtomicUsize>,
}

impl Ticker for Counts {
    fn advance(&mut self, _dt: f32) -> bool {
        self.ticks.fetch_add(1, Ordering::Relaxed);
        true
    }
}

/// A ticker that panics must not take the other registrations with it.
///
/// The registry is moved out of the runtime to be advanced — tickers write signals, so they cannot
/// run under a live borrow — and the restore used to be a statement after the call. Unwinding
/// through it dropped the registry: every other ticker, animation and timer in the session stopped
/// existing, and no repaint can bring them back.
#[test]
fn a_panicking_ticker_leaves_the_other_registrations_intact() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let ticks = Arc::new(AtomicUsize::new(0));
    let armed = Arc::new(AtomicBool::new(true));
    {
        let mut rt = runtime.borrow_mut();
        rt.register_ticker(Box::new(PanicOnce {
            armed: Arc::clone(&armed),
        }));
        rt.register_ticker(Box::new(Counts {
            ticks: Arc::clone(&ticks),
        }));
    }

    let panicked = catch_unwind(AssertUnwindSafe(|| tick(&runtime, 1.0 / 60.0)));
    assert!(panicked.is_err(), "the probe's ticker did not panic");
    assert!(
        runtime.borrow().has_active_tickers(),
        "the panic dropped the ticker registry"
    );

    // The survivor is still registered *and* still ticking, not merely counted.
    tick(&runtime, 1.0 / 60.0);
    assert!(
        ticks.load(Ordering::Relaxed) >= 1,
        "the surviving ticker never advanced after its neighbour panicked"
    );
}

/// An applier that panics must not cost an unrelated unfinished task its result.
///
/// `pump_tasks` takes every slot out to inspect it. Restoring the waiting ones used to happen after
/// the appliers ran, so a panicking applier unwound before it: the other task's receiver was gone,
/// its result would arrive to nobody, and the session would report pending work forever.
#[test]
fn a_panicking_applier_does_not_lose_an_unfinished_task() {
    use super::task::{pump_tasks, spawn_task_with};

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let survivor = Rc::new(std::cell::Cell::new(0u32));

    // One task finishes and its applier panics; the other is still on a worker.
    let _exploding = spawn_task_with(&runtime, || 1u32, |_value| panic!("applier panicked"));
    let (release, blocked) = std::sync::mpsc::channel::<()>();
    let _slow = spawn_task_with(
        &runtime,
        move || {
            blocked.recv().ok();
            2u32
        },
        {
            let survivor = Rc::clone(&survivor);
            move |value| survivor.set(value)
        },
    );

    // Let the first one's result land, then pump into its panic.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut panicked = false;
    while std::time::Instant::now() < deadline && !panicked {
        let outcome = catch_unwind(AssertUnwindSafe(|| pump_tasks(&runtime)));
        panicked = outcome.is_err();
        if !panicked {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
    assert!(panicked, "the exploding applier never ran");

    // The unrelated task still has its slot, so its result still reaches its applier.
    release.send(()).ok();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::time::Instant::now() < deadline && survivor.get() == 0 {
        pump_tasks(&runtime);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(
        survivor.get(),
        2,
        "a panicking applier swallowed an unrelated task's result"
    );
}

/// A batch that unwinds closes itself, so later writes still flush.
///
/// Running a user callback from a destructor that is already unwinding means a second panic, and a
/// second panic during an unwind aborts the process — no boundary survives that, so the effects are
/// dropped. Closing is the other half: a depth stuck above zero swallows every later write, and the
/// session looks alive while nothing invalidates.
#[test]
fn a_batch_that_unwinds_closes_without_running_effects() {
    use super::signal::Signal;

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let value = Signal::new(Rc::clone(&runtime), 0u32);

    let panicked = catch_unwind(AssertUnwindSafe(|| {
        batch(&runtime, || {
            value.set(1);
            assert_eq!(runtime.borrow().open_batch_scopes(), 1, "the batch did not open");
            panic!("batch body panicked");
        });
    }));
    assert!(panicked.is_err(), "the probe's body did not panic");
    assert_eq!(
        runtime.borrow().open_batch_scopes(),
        0,
        "the unwinding batch left its scope open, so every later write would be swallowed"
    );

    // And the next one behaves: it opens to one level and closes again.
    batch(&runtime, || {
        value.set(2);
        assert_eq!(runtime.borrow().open_batch_scopes(), 1);
    });
    assert_eq!(runtime.borrow().open_batch_scopes(), 0);
}

/// An effect that panics must not stop the queue behind it from being drained, ever again.
///
/// The dispatcher marks itself busy before calling user code so a nested write appends instead of
/// recursing. That mark was reset by a statement after the loop, which an unwind skips: from the
/// first caught effect panic onward, every write believed a drain was already running, appended to a
/// queue nothing would drain, and the window kept up while nothing reacted. A guard resets it now,
/// and the actions the failed settle still owed are discarded and counted rather than run against a
/// graph the panic may have left half updated.
#[test]
fn a_panicking_effect_does_not_stop_the_next_one_from_running() {
    use super::effect::Effect;
    use super::signal::Signal;
    use std::cell::Cell;

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let trigger = Signal::new(Rc::clone(&runtime), 0u32);
    let other = Signal::new(Rc::clone(&runtime), 0u32);
    let ran = Rc::new(Cell::new(0usize));

    let failing = trigger.clone();
    let _first = Effect::new(Rc::clone(&runtime), move || {
        if failing.get() == 1 {
            panic!("effect panicked");
        }
    });
    let watched = other.clone();
    let counted = Rc::clone(&ran);
    let _second = Effect::new(Rc::clone(&runtime), move || {
        watched.get();
        counted.set(counted.get() + 1);
    });
    let before = ran.get();
    assert_eq!(before, 1, "the probe's second effect runs once at creation");

    let panicked = catch_unwind(AssertUnwindSafe(|| trigger.set(1)));
    assert!(panicked.is_err(), "the probe's effect did not panic");

    other.set(2);
    assert_eq!(
        ran.get(),
        before + 1,
        "a caught effect panic left the dispatcher believing a drain was live, so later writes \
         queued work that never ran"
    );
}

/// A derivation whose recompute panics must stay dirty, so the next read retries.
///
/// The dirty flag is cleared before the compute runs (that is what stops a cyclic re-entry from
/// looping). A panic in the compute therefore left the slot claiming to be clean while it still
/// held the previous answer, so every later read handed that answer back and nothing ever tried
/// again: one failure became a value that silently sticks.
#[test]
fn a_computed_that_panics_retries_instead_of_looking_clean() {
    use super::signal::Signal;

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let divisor = Signal::new(Rc::clone(&runtime), 2i32);
    let quotient = divisor.map(|d| 100 / d);
    assert_eq!(quotient.get(), 50);

    divisor.set(0);
    let first = catch_unwind(AssertUnwindSafe(|| quotient.get()));
    assert!(first.is_err(), "the probe's derivation did not panic");
    let second = catch_unwind(AssertUnwindSafe(|| quotient.get()));
    assert!(
        second.is_err(),
        "the failed derivation was marked clean, so the pre-failure cache was handed back as fresh"
    );

    divisor.set(5);
    assert_eq!(quotient.get(), 20, "the derivation recovers once it can compute again");
}
