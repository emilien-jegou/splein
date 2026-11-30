// Responsibility: The `use_animated` hook — a value whose writes are animated, plus the
// `.animated(transition)` follower sugar.

use std::cell::RefCell;
use std::rc::Rc;

use crate::anim::spring::Spring;
use crate::anim::transition::Transition;
use crate::reactive::hooks::{current_scope, next_slot, no_scope, recall_value, remember_value};
use crate::reactive::readable::Readable;
use crate::reactive::runtime::ReactiveRuntime;
use crate::reactive::signal::Signal;

/// A value you write to; reads give the animated present.
///
/// This is motion's `useMotionValue` with a transition attached: `x.set(100.)`
/// retargets the follower (a spring continues from where it is, a tween
/// replays — the same honesty [`Transition`] declares), and `x.get()` is the
/// value *as it is*, so every binding downstream glides.
#[derive(Clone)]
pub struct Animated {
    target: Signal<f32>,
    out: Signal<f32>,
}

impl Animated {
    /// Writes the target; the output glides toward it.
    pub fn set(&self, value: f32) {
        self.target.set(value);
    }

    /// The animated value as it is right now.
    pub fn get(&self) -> f32 {
        self.out.get()
    }

    /// The animated output, to bind to an element prop.
    pub fn signal(&self) -> Signal<f32> {
        self.out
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

/// `use_animated` — a value whose writes are animated by `transition`.
///
/// Inside a hook scope the follower recalls across rebuilds, keeping position
/// and velocity through a list change; outside one it degrades to a fresh
/// follower, the same honesty `use_transition` shows an anonymous scope.
pub fn use_animated(initial: f32, transition: Transition) -> Animated {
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
    let out = transition.on(target);
    let animated = Animated { target, out };
    if scope.stable {
        remember_value(&scope, slot, &animated);
    }
    animated
}

/// `use_spring` — the common spelling: a value whose writes settle on physics.
pub fn use_spring(initial: f32) -> Animated {
    use_animated(initial, Transition::spring(Spring::snappy()))
}

/// `.animated(transition)` — a follower over any readable `f32` value.
///
/// The signal you keep writing stays the truth; the returned signal is its
/// animated present. This is `transition.on(value)` spelled at the call site
/// where the sentence reads better. Not a hook — call it where the follower
/// lives for as long as you hold its signal.
pub trait AnimatedExt {
    /// Follows `self` through `transition`.
    fn animated(&self, transition: Transition) -> Signal<f32>;
}

impl<S: Readable<f32> + Clone + 'static> AnimatedExt for S {
    fn animated(&self, transition: Transition) -> Signal<f32> {
        transition.on(self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reactive::ambient_guard;
    use crate::reactive::hooks::Cx;
    use crate::reactive::runtime::tick;

    #[test]
    #[ntest::timeout(30_000)]
    fn a_write_glides_instead_of_jumping() {
        let rt = Rc::new(RefCell::new(ReactiveRuntime::default()));
        let cx = Cx::new(Rc::clone(&rt));
        let _ambient = ambient_guard(&rt);
        let x = cx.enter_keyed("row", || use_spring(0.0));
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
        let first = cx.enter_keyed("row", || use_spring(0.0));
        first.set(50.0);
        tick(&rt, 1.0 / 60.0);
        let mid = first.get();
        let second = cx.enter_keyed("row", || use_spring(0.0));
        assert_eq!(second.get(), mid, "the recalled follower keeps its position");
    }
}

