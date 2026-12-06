// Responsibility: What a drag does to a `Latest` — overwrite, one drain, terminate.

use super::*;

#[test]
fn a_second_offer_does_not_ask_for_a_second_drain() {
    let latest = Latest::new();
    assert!(latest.offer(1u8), "the first offer starts the drain");
    assert!(!latest.offer(2), "a value offered mid-drain is picked up by it");
    assert!(!latest.offer(3));
    assert!(latest.in_flight());
}

#[test]
fn the_drain_always_sees_the_newest_value_and_then_ends() {
    let latest = Latest::new();
    latest.offer(1u8);
    latest.offer(2);
    latest.offer(3);
    assert_eq!(latest.take(), Some(3), "a drag is its last write, not its first");
    assert_eq!(latest.take(), None, "the drain terminates on an empty slot");
    assert!(!latest.in_flight(), "an ended drain lets the next gesture start one");
    assert!(latest.offer(4), "and the next gesture does start one");
}

#[test]
fn a_drain_loop_cannot_spin_on_a_value_it_already_took() {
    let latest = Latest::new();
    latest.offer(1u8);
    let mut seen = Vec::new();
    while let Some(value) = latest.take() {
        seen.push(value);
    }
    assert_eq!(seen, vec![1]);
}

#[test]
fn handles_share_the_slot() {
    let latest = Latest::new();
    let off_thread = latest.clone();
    latest.offer(9u8);
    assert_eq!(off_thread.take(), Some(9), "the worker and the caller share one slot");
}
