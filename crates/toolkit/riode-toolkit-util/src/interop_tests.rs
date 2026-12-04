//! Tests for the landing policy: timestamps are events, values are state.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use riode_core::reactive::computed::Computed;
use riode_core::reactive::task::AsyncValue;
use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::{Clock, ClockSlot, ManualClock, Runtime};

use crate::interop::AsyncLanding;

fn harness() -> (Runtime, ManualClock) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let clock = ManualClock::new(Instant::now());
    (runtime, clock)
}

#[test]
fn identical_payload_relands_move_updated_at_forward() {
    let (rt, clock) = harness();
    let landing: AsyncLanding<String> = AsyncLanding::new(&rt, ClockSlot::new(clock.clone()));

    let first = clock.now();
    landing.land(&AsyncValue::Ready("same".to_string()), false);
    assert_eq!(landing.data.get(), Some("same".to_string()));
    assert_eq!(landing.updated_at.get(), Some(first));

    // Same payload, clock advanced between the landings. The data is unchanged
    // state and must not re-notify; the landing is an event and the timestamp
    // must move with it. (`set_if_changed` on `updated_at` — the reviewed bug —
    // cannot pass this: it would treat the landing as a value and hold the
    // first landing's instant for a value that has just landed a second time.)
    let second = clock.advance(Duration::from_secs(30));
    landing.land(&AsyncValue::Ready("same".to_string()), false);

    assert_eq!(landing.updated_at.get(), Some(second), "the landing timestamp moved");
    assert!(second > first);
    assert_eq!(landing.data.get(), Some("same".to_string()), "the payload did not change");
}

#[test]
fn two_landings_in_one_clock_tick_still_re_notify_stale_readers() {
    let (rt, clock) = harness();
    let landing: AsyncLanding<u32> = AsyncLanding::new(&rt, ClockSlot::new(clock.clone()));

    // A stale-time reader over `updated_at`: it recomputes only when the
    // landing actually writes. With `set_if_changed` on `updated_at` the
    // second same-tick landing writes nothing and this count stays at 1.
    let recomputes = Rc::new(Cell::new(0u32));
    let observed = {
        let updated_at = landing.updated_at;
        let recomputes = Rc::clone(&recomputes);
        Computed::new(Rc::clone(&rt), move || {
            recomputes.set(recomputes.get() + 1);
            updated_at.get()
        })
    };
    let _ = observed.get();
    assert_eq!(recomputes.get(), 1, "one initial computation");

    let at = clock.now();
    landing.land(&AsyncValue::Ready(1u32), false);
    let _ = observed.get();
    landing.land(&AsyncValue::Ready(1u32), false);
    let _ = observed.get();

    assert_eq!(landing.updated_at.get(), Some(at));
    assert_eq!(recomputes.get(), 3, "each landing is an event, even in one tick");
}

#[test]
fn failed_without_keep_previous_blanks_data_and_timestamp() {
    let (rt, clock) = harness();
    let landing: AsyncLanding<u32> = AsyncLanding::new(&rt, ClockSlot::new(clock.clone()));

    landing.land(&AsyncValue::Ready(5u32), false);
    assert_eq!(landing.data.get(), Some(5));
    assert!(landing.updated_at.get().is_some());

    landing.land(&AsyncValue::Failed("boom".to_string()), false);

    assert_eq!(landing.data.get(), None, "the failed read blanked the data");
    assert_eq!(
        landing.updated_at.get(),
        None,
        "the age of the data cannot outlive the data"
    );
    assert!(!landing.fetching.get());
}

#[test]
fn keep_previous_holds_value_and_timestamp_through_loading_and_failure() {
    let (rt, clock) = harness();
    let landing: AsyncLanding<u32> = AsyncLanding::new(&rt, ClockSlot::new(clock.clone()));

    landing.land(&AsyncValue::Ready(5u32), false);
    let landed_at = landing.updated_at.get();

    landing.land(&AsyncValue::Loading, true);
    assert_eq!(landing.data.get(), Some(5), "the previous value stays on screen");
    assert_eq!(landing.updated_at.get(), landed_at, "so does when it landed");
    assert!(landing.fetching.get());

    landing.land(&AsyncValue::Failed("boom".to_string()), true);
    assert_eq!(landing.data.get(), Some(5));
    assert_eq!(landing.updated_at.get(), landed_at);
    assert!(!landing.fetching.get());
}
