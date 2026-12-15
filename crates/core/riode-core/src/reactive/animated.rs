// Responsibility: The `Animated` value — a value whose writes are animated — and the
// `.tracked(transition)` follower sugar on any readable.

use std::cell::RefCell;
use std::rc::Rc;

use super::hooks::{current_scope, next_slot, no_scope, recall_value, remember_value};
use super::imports::{Transition, TransitionCell};
use super::ReactiveRuntime;
use super::Readable;
use super::Signal;

/// A value you write to; reads give the animated present.
///
/// This is motion's `useMotionValue` with a transition attached: `x.set(100.)`
/// retargets the follower (a spring continues from where it is, a tween
/// replays — the same honesty [`Transition`] declares), and `x()` is the
/// value *as it is*, so every binding downstream glides.
#[derive(Clone)]
pub struct Animated {
    target: Signal<f32>,
    out: Signal<f32>,
    /// The follower that owns the position and velocity. A write to `out` alone would be
    /// overwritten by the next pump gliding from wherever this still is.
    cell: Rc<TransitionCell>,
}

impl Animated {
    /// Writes the target; the output glides toward it.
    pub fn set(&self, value: f32) {
        self.target.set(value);
    }

    /// Writes the target *and* lands on it now, leaving the transition armed.
    ///
    /// The one write that must not glide: a test asserting a position, a resize handing a new
    /// layout, a drag start adopting the pointer. Motion is not disarmed — the next `set` glides
    /// from here, which is the difference between this and swapping in an `instant()` transition.
    pub fn jump_to(&self, value: f32) {
        self.target.set(value);
        self.cell.snap_to(value);
    }

    /// The animated value as it is right now. Prefer the call spelling, `x()`,
    /// when reading a handle.
    pub fn get(&self) -> f32 {
        self.out.get()
    }

    /// The animated output, to bind to an element prop.
    pub fn signal(&self) -> Signal<f32> {
        self.out
    }
}

/// The animated value is a read capability like any other: a helper that formats or compares it
/// takes `impl SignalRead<f32>`, which is how a follower written for an animation serves an
/// ordinary reader without exposing the frame loop.
impl super::readable::SignalRead<f32> for Animated {
    fn get(&self) -> f32 {
        self.out.get()
    }
}

/// An animated value reads as its current, tracked output.
impl FnOnce<()> for Animated {
    type Output = f32;

    extern "rust-call" fn call_once(self, _: ()) -> f32 {
        self.get()
    }
}

impl FnMut<()> for Animated {
    extern "rust-call" fn call_mut(&mut self, _: ()) -> f32 {
        self.get()
    }
}

impl Fn<()> for Animated {
    extern "rust-call" fn call(&self, _: ()) -> f32 {
        self.get()
    }
}

impl Readable<f32> for Animated {
    fn read(&self) -> f32 {
        self.out.get()
    }

    fn owner(&self) -> Rc<RefCell<ReactiveRuntime>> {
        self.out.owner()
    }

    fn attach(&self, ticker: Box<dyn crate::reactive::ticker::Ticker>) {
        self.out.attach(ticker);
    }
}

/// The body of [`Transition::animate`](crate::anim::Transition::animate) — a value whose
/// writes are animated by `transition`.
///
/// Inside a hook scope the follower recalls across rebuilds, keeping position
/// and velocity through a list change; outside one it degrades to a fresh
/// follower, the same honesty `bind` shows an anonymous scope.
pub(crate) fn animate_value(initial: f32, transition: Transition) -> Animated {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);

    if scope.stable {
        if let Some(animated) = recall_value::<Animated>(&scope, slot) {
            return animated;
        }
    }

    let target = Signal::new(scope.runtime(), initial);
    let (out, cell) = transition.track_with_cell(target);
    let animated = Animated { target, out, cell };
    if scope.stable {
        remember_value(&scope, slot, &animated);
    }
    animated
}

/// `.tracked(transition)` — a follower over any readable `f32` value.
///
/// The signal you keep writing stays the truth; the returned signal is its
/// animated present. This is `transition.track(value)` spelled at the call site
/// where the sentence reads better, and the past participle is what keeps the
/// direction honest: `value.tracked(t)` **is** `t.track(value)`, never the other
/// way round — writing to `value` is what moves the result. Not a hook — the
/// follower lives for as long as you hold its signal, and `Transition::bind` is
/// the form that survives a rebuild.
pub trait AnimatedExt {
    /// Returns `self` as tracked through `transition`.
    fn tracked(&self, transition: Transition) -> Signal<f32>;
}

impl<S: Readable<f32> + Clone + 'static> AnimatedExt for S {
    fn tracked(&self, transition: Transition) -> Signal<f32> {
        transition.track(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::super::ambient_guard;
    use super::super::tick;
    use super::super::Cx;
    use super::*;

    #[test]
    #[ntest::timeout(30_000)]
    fn a_write_glides_instead_of_jumping() {
        let rt = Rc::new(RefCell::new(ReactiveRuntime::default()));
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let x = cx.enter_keyed("row", || crate::anim::Spring::snappy().animate(0.0));
        x.set(100.0);
        assert_eq!(x.get(), 0.0, "the write retargets, it does not jump");
        for _ in 0..600 {
            tick(&rt, 1.0 / 60.0);
            if (x.get() - 100.0).abs() < 0.01 {
                return;
            }
        }
        panic!("the follower never settled on the target");
    }

    #[test]
    #[ntest::timeout(30_000)]
    fn the_follower_recalls_across_rebuilds() {
        let rt = Rc::new(RefCell::new(ReactiveRuntime::default()));
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let first = cx.enter_keyed("row", || crate::anim::Spring::snappy().animate(0.0));
        first.set(50.0);
        tick(&rt, 1.0 / 60.0);
        let mid = first.get();
        let second = cx.enter_keyed("row", || crate::anim::Spring::snappy().animate(0.0));
        assert_eq!(
            second.get(),
            mid,
            "the recalled follower keeps its position"
        );
    }

    /// A jump lands before the next frame, and does not disarm the transition.
    #[test]
    #[ntest::timeout(30_000)]
    fn a_jump_lands_now_and_leaves_the_glide_armed() {
        let rt = Rc::new(RefCell::new(ReactiveRuntime::default()));
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let x = cx.enter_keyed("row", || crate::anim::Spring::snappy().animate(0.0));

        x.jump_to(400.0);
        assert_eq!(x.get(), 400.0, "a jump is on screen before any pump");

        // The next write is a glide again: the transition was never disarmed, and the jump landed
        // the track as well as the output, so the frame after it starts from 400.
        x.set(0.0);
        assert_eq!(x.get(), 400.0, "the write retargets, it does not jump");
        tick(&rt, 1.0 / 60.0);
        let after = x.get();
        assert!(
            after < 400.0 && after > 0.0,
            "it glides from where the jump left it, got {after}"
        );
    }

    /// `instant()` is spent before it starts, so one pump is all it takes.
    #[test]
    #[ntest::timeout(30_000)]
    fn an_instant_transition_lands_on_the_first_pump() {
        let rt = Rc::new(RefCell::new(ReactiveRuntime::default()));
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let x = cx.enter_keyed("instant", || {
            crate::anim::Transition::instant().animate(0.0)
        });
        x.set(400.0);
        assert_eq!(
            x.get(),
            0.0,
            "the write still retargets rather than jumping"
        );
        tick(&rt, 1.0 / 60.0);
        assert_eq!(
            x.get(),
            400.0,
            "a zero-duration transition is done when it starts"
        );
    }
}
