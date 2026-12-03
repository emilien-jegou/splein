// Single responsibility: binding a timeline playhead to a progress source,
// directly or with catch-up smoothing.
//
// A scrub is a driver on a timeline, not a new animation system: every write
// of the progress source seeks the timeline. `Scrub::Direct` is the GSAP
// `scrub: true` shape — the playhead snaps to the source. `Scrub::Smooth`
// is `scrub: <seconds>`: the playhead settles toward the source with a
// critically damped spring whose settle time is the given seconds, so a
// jumpy scroll drives a fluid playhead.
//
// The smoothing state is self-contained: a `ScalarTrack` on the progress
// fraction, first-sight snap (the first render must sit exactly where the
// scroll says), retarget-preserving-velocity mid-flight, exact snap on
// settle so a residue never leaves the playhead a hair off the source. The
// ticker retires when settled and re-arms on the next retarget; no frames
// are requested for a still scrub.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::imports::*;
use super::spring::Spring;
use super::timeline::TimelineHandle;
use super::track::ScalarTrack;

/// How a scrubbed playhead follows its source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scrub {
    /// The playhead snaps to the source on every write (GSAP `scrub: true`).
    Direct,
    /// The playhead settles toward the source over roughly `seconds` of
    /// catch-up (GSAP `scrub: <seconds>`), via a critically damped spring.
    /// A non-positive or non-finite span behaves as `Direct`.
    Smooth(f32),
}

/// Per-binding smoothing state. The ticker advances the track and seeks the
// timeline; the effect retargets it on every progress write.
struct SmoothPlay {
    handle: TimelineHandle,
    track: RefCell<Option<ScalarTrack>>,
    spring: Spring,
    running: Cell<bool>,
}

struct SmoothTicker(Rc<SmoothPlay>);

impl Ticker for SmoothTicker {
    fn advance(&mut self, dt: f32) -> bool {
        let (position, settled) = {
            let mut slot = self.0.track.borrow_mut();
            let track = slot.as_mut().expect("ticker running without a track");
            track.advance(dt);
            if track.is_settled() {
                track.position = track.target;
                (track.position, true)
            } else {
                (track.position, false)
            }
        };
        self.0.handle.seek(position);
        if settled {
            self.0.running.set(false);
        }
        !settled
    }
}

/// Spring whose critically damped settle time is roughly `seconds`.
/// A critically damped spring decays as `e^{-omega t}`; visually settled at
/// 4 time constants, so `omega = 4 / seconds`.
fn spring_with_settle(seconds: f32) -> Spring {
    let omega = 4.0 / seconds;
    Spring::new(omega * omega, 2.0 * omega, 1.0)
}

/// Binds a timeline's progress to a source, pausing the timeline's own
/// playhead. `Scrub::Direct` seeks on every write; `Scrub::Smooth(seconds)`
/// settles the playhead toward the source. Returns the subscription — an
/// `Effect` disposes when dropped, so hold it for the binding's lifetime.
pub fn scrub_with(
    handle: TimelineHandle,
    progress: impl Readable<f32> + 'static,
    mode: Scrub,
) -> Effect {
    handle.pause();
    let seconds = match mode {
        Scrub::Direct => None,
        Scrub::Smooth(seconds) if seconds.is_finite() && seconds > 0.0 => Some(seconds),
        Scrub::Smooth(_) => None,
    };
    let Some(seconds) = seconds else {
        return direct_binding(handle, progress);
    };

    let play = Rc::new(SmoothPlay {
        handle,
        track: RefCell::new(None),
        spring: spring_with_settle(seconds),
        running: Cell::new(false),
    });

    let subscribe = play.clone();
    Effect::new(subscribe.handle.runtime(), move || {
        let p = clamp01(progress.read());
        let mut slot = play.track.borrow_mut();
        match slot.as_mut() {
            // First sight: sit exactly where the source says, never ease in
            // from zero on mount.
            None => {
                *slot = Some(ScalarTrack::new(play.spring, p, p));
                drop(slot);
                play.handle.seek(p);
            }
            Some(track) => {
                if track.target != p {
                    track.retarget(p);
                    drop(slot);
                    if !play.running.get() {
                        play.running.set(true);
                        play.handle
                            .runtime()
                            .borrow_mut()
                            .register_ticker(Box::new(SmoothTicker(Rc::clone(&play))));
                    }
                }
            }
        }
    })
}

fn direct_binding(handle: TimelineHandle, progress: impl Readable<f32> + 'static) -> Effect {
    Effect::new(handle.runtime(), move || {
        handle.seek(clamp01(progress.read()));
    })
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

#[cfg(test)]
mod scrub_tests {
    use super::*;
    use super::super::imports::*;
    use super::super::timeline_seq::animate_with;
    use super::super::transition::Transition;
    use super::super::ease::Ease;
    use std::cell::RefCell;

    fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
        Rc::new(RefCell::new(ReactiveRuntime::default()))
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn a_retarget_mid_flight_re_aims_without_stranding() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _guard = ambient_guard(&rt);
        let cell = Rc::new(RefCell::new(0.0));
        let (handle, progress, _binding) = cx.enter_keyed("tl", || {
            let handle = animate_with(0.0, 100.0, Transition::ease(1.0, Ease::Linear), {
                let cell = Rc::clone(&cell);
                move |v| *cell.borrow_mut() = v
            });
            let progress = use_signal(0.0);
            let binding = scrub_with(handle.clone(), progress.clone(), Scrub::Smooth(0.5));
            (handle, progress, binding)
        });
        tick(&rt, 1.0 / 60.0);
        progress.set(1.0);
        tick(&rt, 0.1);
        let mid = handle.progress();
        assert!(mid > 0.0 && mid < 1.0, "mid-flight: {mid}");
        // Reverse the scroll before the catch-up completes: the playhead
        // re-aims from where it is, never snapping and never drifting.
        progress.set(0.0);
        let mut settled = false;
        for _ in 0..600 {
            tick(&rt, 1.0 / 60.0);
            if handle.progress() == 0.0 {
                settled = true;
                break;
            }
        }
        assert!(settled, "the retarget stranded the playhead: {}", handle.progress());
        assert_eq!(*cell.borrow(), 0.0);
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn smooth_scrub_snaps_on_first_sight_then_settles() {
        let rt = runtime();
        let cx = Cx::new(Rc::clone(&rt));
        let _guard = ambient_guard(&rt);
        let cell = Rc::new(RefCell::new(0.0));
        let (handle, progress, _binding) = cx.enter_keyed("tl", || {
            let handle = animate_with(0.0, 100.0, Transition::ease(1.0, Ease::Linear), {
                let cell = Rc::clone(&cell);
                move |v| *cell.borrow_mut() = v
            });
            let progress = use_signal(0.5);
            let binding = scrub_with(handle.clone(), progress.clone(), Scrub::Smooth(0.3));
            (handle, progress, binding)
        });
        tick(&rt, 1.0 / 60.0);
        assert_eq!(handle.progress(), 0.5, "first sight sits at the source");
        progress.set(1.0);
        // Not yet settled.
        tick(&rt, 1.0 / 60.0);
        let mid = handle.progress();
        assert!(mid > 0.5 && mid < 1.0, "smooth scrub catches up gradually, got {mid}");
        for _ in 0..600 {
            tick(&rt, 1.0 / 60.0);
            if handle.progress() == 1.0 {
                assert_eq!(*cell.borrow(), 100.0);
                return;
            }
        }
        panic!("smooth scrub never reached the source: {}", handle.progress());
    }
}
