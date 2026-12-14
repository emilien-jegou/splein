// Responsibility: The velocity readout — a signal's rate of change in units
// per second, sampled per frame.
//
// Motion's `useVelocity(x)` shape. The machinery underneath already exists —
// a spring's `ScalarTrack` carries its own velocity and a gesture hands one
// off through `set_with_velocity` — but both are internal to a follower; this
// is the public readout over any value source.
//
// The sampling is frame-driven and passive: a ticker reads the source once
// per frame, reports `(now − last) / dt` while it changes and exactly 0.0 on
// the first still frame — a value that stopped *is* stopped, no decay curve,
// because the honest answer to "how fast is it moving" after a still frame is
// zero. `is_active` is `false`: the hook never asks the frame loop for
// frames, it rides the ones the value's own animation already causes, so a
// velocity nobody reads costs nothing.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::hooks::use_signal;
use super::{Readable, ReactiveRuntime, Signal, Ticker};

/// One shared source: the ticker and the registration site both read the
/// same boxed reader, so the source moves once, at construction.
struct SharedSource(Rc<Box<dyn Readable<f32>>>);

impl super::readable::SignalRead<f32> for SharedSource {
    fn get(&self) -> f32 {
        self.0.get()
    }
}

impl Readable<f32> for SharedSource {
    fn read(&self) -> f32 {
        self.0.read()
    }

    fn owner(&self) -> Rc<RefCell<ReactiveRuntime>> {
        self.0.owner()
    }

    fn attach(&self, ticker: Box<dyn Ticker>) {
        self.0.attach(ticker);
    }
}

struct VelocityTicker {
    source: SharedSource,
    prev: Cell<f32>,
    have_prev: Cell<bool>,
    out: Signal<f32>,
}

impl Ticker for VelocityTicker {
    fn advance(&mut self, dt: f32) -> bool {
        let now = self.source.read();
        let prev = self.prev.replace(now);
        let have_prev = self.have_prev.replace(true);
        let vx = if have_prev && dt > 0.0 && now != prev {
            (now - prev) / dt
        } else {
            0.0
        };
        self.out.set_if_changed(vx);
        true
    }

    fn is_active(&self) -> bool {
        false
    }
}

/// The rate `source` changes at, in units per second — the same channel a
/// gesture's release hand-off carries, read per frame. A still value reads
/// exactly `0.0`; a value animated per frame reads its per-frame slope.
pub(crate) fn velocity_hook(source: impl Readable<f32> + 'static) -> Signal<f32> {
    let out = use_signal(0.0);
    let shared = Rc::new(SharedSource(Rc::new(Box::new(source))));
    shared.attach(Box::new(VelocityTicker {
        source: SharedSource(Rc::clone(&shared.0)),
        prev: Cell::new(0.0),
        have_prev: Cell::new(false),
        out,
    }));
    out
}

/// `.velocity()` on any readable `f32` — the rate it changes at, in units per second.
///
/// This is [`velocity_hook`] said at the call site where it reads better: the value is the subject,
/// so the value is the receiver. A gesture's release hand-off and an animated value's per-frame
/// slope are the same channel; `drag_value.value.velocity()` is that in five words.
///
/// The hook slot is claimed inside, so a rebuilt row finds its own ticker exactly as before.
pub trait VelocityExt {
    /// The rate this value changes at.
    fn velocity(&self) -> Signal<f32>;
}

impl<S: Readable<f32> + Clone + 'static> VelocityExt for S {
    fn velocity(&self) -> Signal<f32> {
        velocity_hook(self.clone())
    }
}

#[cfg(test)]
mod velocity_tests {
    use super::*;
    use super::super::ambient_guard;
    use super::super::tick;
    use super::super::hooks::Cx;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
        Rc::new(RefCell::new(ReactiveRuntime::default()))
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_value_moving_per_frame_reports_its_slope() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _guard = ambient_guard(&rt);
        let (x, vx) = cx.enter_keyed("v", || {
            let x = use_signal(0.0);
            let vx = x.clone().velocity();
            (x, vx)
        });
        // First sighting has no previous frame: zero, not nonsense.
        tick(&rt, 1.0 / 60.0);
        assert_eq!(vx.get(), 0.0);
        // 60 units in one 1/60 s frame is 3600 per second.
        x.set(60.0);
        tick(&rt, 1.0 / 60.0);
        assert!((vx.get() - 3600.0).abs() < 1e-3, "slope: {}", vx.get());
        // A still frame reads exactly zero — stopped is stopped.
        tick(&rt, 1.0 / 60.0);
        assert_eq!(vx.get(), 0.0);
    }
}
