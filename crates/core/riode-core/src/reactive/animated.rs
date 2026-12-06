// Responsibility: The `Animated` value — a value whose writes are animated — and the
// `.tracked(transition)` follower sugar on any readable.

use std::cell::RefCell;
use std::rc::Rc;

use super::imports::Transition;
use super::hooks::{current_scope, next_slot, no_scope, recall_value, remember_value};
use super::Readable;
use super::ReactiveRuntime;
use super::Signal;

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
    let out = transition.track(target);
    let animated = Animated { target, out };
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
    use super::*;
    use super::super::ambient_guard;
    use super::super::Cx;
    use super::super::tick;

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
        assert_eq!(second.get(), mid, "the recalled follower keeps its position");
    }
}

