// Responsibility: The injectable clock every time-shaped toolkit reads.

// A toolkit that calls `Instant::now()` directly cannot be tested without
// sleeping, and a TTL test that sleeps is a slow, flaky test. So time is a
// trait, and the value lives on the runtime (see `shared`), which means one
// clock per runtime and a test that swaps in a manual one before mounting.

use std::cell::Cell;
use std::time::{Duration, Instant};

use crate::shared::{Runtime, Shared};

/// The scheduler's clock: what `stale_after`, `gc_after`, backoff and debounce
/// measure against.
///
/// Distinct from `use_frame_clock` (a display clock that ticks per frame) and
/// from `use_wall_clock` in `riode-toolkit-io` (a civil-time reading). Three
/// clocks, three questions.
pub trait Clock: 'static {
    /// The current instant.
    fn now(&self) -> Instant;
}

/// Wall time from the operating system. The default.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// A clock that only moves when a test says so.
///
/// Cloning shares the same reading, so a test can hold a handle while the
/// toolkit holds another.
#[derive(Clone, Debug)]
pub struct ManualClock {
    base: std::rc::Rc<Cell<Instant>>,
}

impl ManualClock {
    /// A manual clock starting at `start`.
    pub fn new(start: Instant) -> Self {
        Self {
            base: std::rc::Rc::new(Cell::new(start)),
        }
    }

    /// A manual clock starting at the process's own epoch plus `offset`.
    pub fn from_offset(offset: Duration) -> Self {
        let start = Instant::now()
            .checked_add(offset)
            .unwrap_or_else(Instant::now);
        Self::new(start)
    }

    /// Moves the clock forward, returning the new reading.
    pub fn advance(&self, by: Duration) -> Instant {
        // Clamped, not `+`: an advance past the last representable `Instant`
        // keeps the reading the clock already had instead of panicking the frame.
        let next = crate::counter::instant_after(self.base.get(), by);
        self.base.set(next);
        next
    }

    /// Jumps to an absolute reading.
    pub fn set(&self, at: Instant) {
        self.base.set(at);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Instant {
        self.base.get()
    }
}

/// The clock for this runtime, installed on first use.
pub fn clock_of(runtime: &Runtime) -> Shared<ClockSlot> {
    Shared::with(runtime, || ClockSlot {
        clock: std::rc::Rc::new(std::cell::RefCell::new(std::rc::Rc::new(SystemClock))),
    })
}

/// Replaces this runtime's clock.
///
/// The slot is written *through*, not replaced: a `Stopwatch`, a flight or a
/// timer built before the swap cloned the slot, and replacing the shared value
/// would leave every one of them reading the old clock forever.
pub fn set_clock(runtime: &Runtime, clock: impl Clock) -> Shared<ClockSlot> {
    let slot = clock_of(runtime);
    slot.install(clock);
    slot
}

/// The indirection that lets one runtime hold any clock.
///
/// Interior mutability in the inner `Rc` is what makes [`set_clock`] reachable
/// from a consumer that captured the slot: cloning the slot shares the clock.
#[derive(Clone)]
pub struct ClockSlot {
    clock: std::rc::Rc<std::cell::RefCell<std::rc::Rc<dyn Clock>>>,
}

impl ClockSlot {
    /// Wraps a clock.
    pub fn new(clock: impl Clock) -> Self {
        Self {
            clock: std::rc::Rc::new(std::cell::RefCell::new(std::rc::Rc::new(clock))),
        }
    }

    /// Swaps the clock every clone of this slot reads.
    pub fn install(&self, clock: impl Clock) {
        *self.clock.borrow_mut() = std::rc::Rc::new(clock);
    }

    /// The current reading.
    pub fn now(&self) -> Instant {
        self.clock.borrow().now()
    }

    /// How long since `then`.
    pub fn elapsed_since(&self, then: Instant) -> Duration {
        self.now().saturating_duration_since(then)
    }

    /// Whether `then` is further back than `limit`.
    pub fn older_than(&self, then: Instant, limit: Duration) -> bool {
        self.elapsed_since(then) > limit
    }

}

impl Default for ClockSlot {
    fn default() -> Self {
        Self::new(SystemClock)
    }
}

impl std::fmt::Debug for ClockSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClockSlot").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    fn runtime() -> Runtime {
        Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()))
    }

    #[test]
    fn a_slot_cloned_before_the_swap_still_sees_the_new_clock() {
        let rt = runtime();
        let early = ClockSlot::clone(&clock_of(&rt));
        let manual = ManualClock::from_offset(Duration::from_secs(3_600));

        set_clock(&rt, manual.clone());

        // The consumer captured the slot before the swap; it must still advance.
        let before = early.now();
        manual.advance(Duration::from_secs(30));
        assert_eq!(early.now().duration_since(before), Duration::from_secs(30));
    }
}
