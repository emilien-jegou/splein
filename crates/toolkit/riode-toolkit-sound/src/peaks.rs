// Responsibility: Peak metering — the observation-driven level taps.

use riode_core::reactive::{ReactiveRuntime, Signal};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// One peak sample from a node: one level per channel, `0.0..=1.0`.
///
/// Nothing in this crate produces one yet. The CLI snapshot backend cannot — `pw-top -b` carries no
/// peak column, which the note at the foot of this file records against a live daemon — so samples
/// arrive only with the native `pipewire` feature (real per-channel meter taps). The head itself is
/// backend-agnostic: it is fed, it does not ask.
#[derive(Clone, Debug, PartialEq)]
pub struct PeakSample {
    pub node_id: u32,
    /// One level per channel, 0..=1.
    pub levels: Vec<f32>,
}

/// The peaks head for one node: per-channel levels, observed into existence.
/// The spec's rule — a peak nobody watches costs nothing — is realized as an
/// explicit guard: [`Peaks::observe`] enables sampling, dropping it disables.
#[derive(Clone)]
pub struct Peaks {
    levels: Signal<Vec<f32>>,
    enabled: Signal<bool>,
    /// Live observers of this tap; sampling stops when the count hits zero.
    observers: Rc<Cell<usize>>,
}

impl Peaks {
    /// A peaks head over a node with `channel_count` channels, all levels at zero.
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>, channel_count: usize) -> Self {
        Self {
            levels: Signal::new(Rc::clone(&runtime), vec![0.0; channel_count]),
            enabled: Signal::new(runtime, false),
            observers: Rc::new(Cell::new(0)),
        }
    }

    /// Per-channel levels, 0..=1 each.
    pub fn levels(&self) -> Signal<Vec<f32>> {
        self.levels
    }

    /// The level of one channel (clamped to the channel count).
    pub fn level(&self, channel: usize) -> f32 {
        self.levels.get().get(channel).copied().unwrap_or(0.0)
    }

    /// Whether the tap is currently observed.
    pub fn enabled(&self) -> Signal<bool> {
        self.enabled
    }

    /// Marks the tap as observed. The returned guard disables it on drop, so
    /// the poller can idle while no meter is on screen. Guards are refcounted:
    /// the tap stays enabled until the LAST guard drops.
    pub fn observe(&self) -> Observation {
        self.observers.set(self.observers.get() + 1);
        self.enabled.set(true);
        Observation {
            enabled: self.enabled,
            observers: Rc::clone(&self.observers),
        }
    }

    /// Applies one sample while observed; ignored otherwise.
    pub fn handle(&self, sample: &PeakSample, node_id: u32) {
        if !self.enabled.get() {
            return;
        }
        if sample.node_id != node_id {
            return;
        }
        self.levels.set(sample.levels.clone());
    }
}

/// The observation guard: dropping it stops the tap — but only when it is the
/// last live guard for the head.
pub struct Observation {
    enabled: Signal<bool>,
    observers: Rc<Cell<usize>>,
}

impl Drop for Observation {
    fn drop(&mut self) {
        let remaining = self.observers.get().saturating_sub(1);
        self.observers.set(remaining);
        if remaining == 0 {
            self.enabled.set_false();
        }
    }
}

// CLI-backend note: `pw-top -b` carries no peak column (verified against a
// live daemon: `S ID QUANT RATE WAIT BUSY W/Q B/Q ERR FORMAT NAME`), so the
// CLI backend cannot feed this head. Peaks land with the reserved native
// `pipewire` feature (real per-channel meter taps); the head and the
// observation guard are backend-agnostic and fully testable now.

#[cfg(test)]
#[path = "peaks_tests.rs"]
mod peaks_tests;
