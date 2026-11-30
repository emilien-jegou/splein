// Responsibility: Peak metering — the observation-driven level taps.

use riode_core::reactive::{ReactiveRuntime, Signal};
use std::cell::RefCell;
use std::rc::Rc;

/// One peak sample from a node. The CLI backend reads `pw-top -b`, which
/// reports a single peak per node; the (reserved) native `pipewire` backend
/// reports real per-channel taps. The head takes levels as given.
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
}

impl Peaks {
    /// A peaks head over a node with `channel_count` channels, all levels at zero.
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>, channel_count: usize) -> Self {
        Self {
            levels: Signal::new(Rc::clone(&runtime), vec![0.0; channel_count]),
            enabled: Signal::new(runtime, false),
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
    /// the poller can idle while no meter is on screen.
    pub fn observe(&self) -> Observation {
        self.enabled.set(true);
        Observation {
            enabled: self.enabled,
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

/// The observation guard: dropping it stops the tap.
pub struct Observation {
    enabled: Signal<bool>,
}

impl Drop for Observation {
    fn drop(&mut self) {
        self.enabled.set_false();
    }
}

// CLI-backend note: `pw-top -b` carries no peak column (verified against a
// live daemon: `S ID QUANT RATE WAIT BUSY W/Q B/Q ERR FORMAT NAME`), so the
// CLI backend cannot feed this head. Peaks land with the reserved native
// `pipewire` feature (real per-channel meter taps); the head and the
// observation guard are backend-agnostic and fully testable now.
