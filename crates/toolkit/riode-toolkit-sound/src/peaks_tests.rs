//! Tests for the peaks head: the observation guard, and the node filter that keeps one tap's samples
//! out of another's.
//!
//! Nothing here parses a `pw-top -b` row. That parser is gone with the branch that assumed the batch
//! output carries a peak column; the note at the foot of `peaks.rs` records what the live daemon
//! actually prints, and the comment on `PeakSample` used to contradict it.

use crate::peaks::{PeakSample, Peaks};
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use std::cell::RefCell;
use std::rc::Rc;

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

#[test]
fn samples_only_apply_while_observed_and_for_the_node() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let peaks = Peaks::new(Rc::clone(&rt), 2);
    let other = PeakSample { node_id: 99, levels: vec![0.9] };
    peaks.handle(&other, 56);
    assert_eq!(peaks.levels().get(), vec![0.0, 0.0]); // not observed yet
    let _guard = peaks.observe();
    let sample = PeakSample { node_id: 56, levels: vec![0.3, 0.6] };
    peaks.handle(&sample, 56);
    assert_eq!(peaks.levels().get(), vec![0.3, 0.6]);
    assert!(peaks.level(1) > 0.5);
    // a different node's sample never lands here
    peaks.handle(&other, 56);
    assert_eq!(peaks.levels().get(), vec![0.3, 0.6]);
}

#[test]
fn dropping_the_observation_disables_the_tap() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let peaks = Peaks::new(Rc::clone(&rt), 1);
    {
        let _guard = peaks.observe();
        assert!(peaks.enabled().get());
    }
    assert!(!peaks.enabled().get());
    let sample = PeakSample { node_id: 56, levels: vec![0.5] };
    peaks.handle(&sample, 56);
    assert_eq!(peaks.levels().get(), vec![0.0]);
}
#[test]
fn the_tap_survives_until_the_last_observer_drops() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let peaks = Peaks::new(Rc::clone(&rt), 1);
    let first = peaks.observe();
    let _second = peaks.observe();
    drop(first);
    assert!(peaks.enabled().get());
    let sample = PeakSample { node_id: 56, levels: vec![0.5] };
    peaks.handle(&sample, 56);
    assert_eq!(peaks.levels().get(), vec![0.5]);
}
