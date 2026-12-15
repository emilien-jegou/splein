// Responsibility: The eviction arithmetic — what a claim protects, when a window starts, and what the
// cache does on its own.

// The scope-level half of this lives in `tests/eviction.rs`, because it needs a component body. What
// is here is the cache's own rule, driven by a manual clock: no component, no pump, no frame.

use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::{set_clock, Clock, ManualClock};

use super::*;

/// A runtime on a clock a test moves by hand, and its cache. No component body: the rule below the
/// hook is a rule about the map, and it should be provable without one.
fn harness() -> (Runtime, ManualClock, Shared<QueryClient>) {
    let runtime: Runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let clock = ManualClock::new(Instant::now());
    set_clock(&runtime, clock.clone());
    let client = query_client_of(&runtime);
    (runtime, clock, client)
}

/// One claim, held and released: the whole rule in one test.
#[test]
fn a_claim_protects_an_entry_and_releasing_it_starts_the_window() {
    let (runtime, clock, client) = harness();
    let key = 7u32;

    let entry = client.entry::<u32, String>(&runtime, key, Duration::ZERO, Duration::from_secs(60));
    let claim = entry.observe();
    assert_eq!(client.observers::<u32, String>(&key), Some(1));

    // An hour into a sixty-second window, and nothing may be collected: the window is about readers,
    // and there is a reader.
    clock.advance(Duration::from_secs(3_600));
    assert_eq!(client.sweep(clock.now()), 0);

    // Let go. The clock the window counts from is the *release*, not the last write — otherwise an
    // entry read for an hour would be collectible the instant its last reader blinked.
    drop(claim);
    assert_eq!(client.observers::<u32, String>(&key), Some(0));
    assert_eq!(
        client.sweep(clock.now()),
        0,
        "the window has only just started"
    );

    clock.advance(Duration::from_secs(61));
    assert_eq!(client.sweep(clock.now()), 1);
    assert!(
        client.find::<u32, String>(&key).is_none(),
        "a forgotten entry is gone, and the next mount is a cold fetch"
    );
}

/// Two claims are two, not one: the count is per lease, so a devtools panel and a component on the
/// same key each hold their own, and neither release speaks for the other.
#[test]
fn the_count_is_per_claim_not_per_entry() {
    let (runtime, clock, client) = harness();
    let key = 8u32;
    let entry = client.entry::<u32, String>(&runtime, key, Duration::ZERO, Duration::ZERO);

    let first = entry.observe();
    let second = entry.observe();
    assert_eq!(client.observers::<u32, String>(&key), Some(2));

    drop(first);
    assert_eq!(client.observers::<u32, String>(&key), Some(1));
    clock.advance(Duration::from_secs(1));
    assert_eq!(client.sweep(clock.now()), 0, "one reader is still reading");

    drop(second);
    clock.advance(Duration::from_secs(1));
    assert_eq!(client.sweep(clock.now()), 1);
}

/// An entry created and never read is collectible from the start: a `find` on a key, or a seed
/// written by `set_data` into an entry nobody mounted, must not be a permanent leak.
#[test]
fn an_entry_created_and_never_read_is_collected_once_its_window_passes() {
    let (runtime, clock, client) = harness();
    let key = 9u32;

    client.entry::<u32, String>(&runtime, key, Duration::ZERO, Duration::from_secs(30));
    assert_eq!(client.len(), 1);
    assert_eq!(client.observers::<u32, String>(&key), Some(0));

    clock.advance(Duration::from_secs(29));
    assert_eq!(client.sweep(clock.now()), 0);
    clock.advance(Duration::from_secs(2));
    assert_eq!(client.sweep(clock.now()), 1);
}

/// The sweep is driven by the cache growing rather than by a timer, so `collect_garbage` is not
/// something an app has to remember to call.
#[test]
fn a_new_key_collects_what_nothing_reads() {
    let (runtime, clock, client) = harness();

    client.entry::<u32, String>(&runtime, 1u32, Duration::ZERO, Duration::from_secs(10));
    clock.advance(Duration::from_secs(11));

    // The cold key's own creation is the sweep.
    client.entry::<u32, String>(&runtime, 2u32, Duration::ZERO, Duration::from_secs(10));

    assert!(
        client.find::<u32, String>(&1u32).is_none(),
        "the aged entry went"
    );
    assert!(client.find::<u32, String>(&2u32).is_some());
}

/// A window of zero still means "after the release", not "immediately": a sweep may not collect an
/// entry in the frame it was let go of, because the mount that let go of it may be re-mounting it.
#[test]
fn a_zero_window_still_waits_for_the_release() {
    let (runtime, clock, client) = harness();
    let key = 10u32;
    let entry = client.entry::<u32, String>(&runtime, key, Duration::ZERO, Duration::ZERO);
    let claim = entry.observe();

    clock.advance(Duration::from_secs(600));
    assert_eq!(client.sweep(clock.now()), 0, "still read");

    drop(claim);
    assert_eq!(
        client.sweep(clock.now()),
        0,
        "a zero window is measured from the release, and the release is now"
    );
    clock.advance(Duration::from_millis(1));
    assert_eq!(client.sweep(clock.now()), 1);
}
