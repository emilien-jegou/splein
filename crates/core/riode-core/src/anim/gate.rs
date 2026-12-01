// Responsibility: The gated-transition follower — a gate's resolved target followed by a transition.

use std::rc::Rc;

use super::imports::*;
use super::transition::Transition;

/// One gated assignment: the gate predicate plus the animated value it drives.
type GateAssignment = (Rc<dyn Fn() -> bool>, Prop<f32>);

/// Turns a set of gated assignments into one animated current value.
///
/// This is what `transition="spring snappy"` on an element routes its gated
/// changes through. The gate's resolution rule — *last active condition
/// wins, else the base, else the default* — produces the target; the
/// transition follows it. Deactivating a gate animates home for free: the
/// target drops back to the base and the follower retargets from wherever
/// it is (retarget-never-restart), so nothing snaps and nothing restarts.
///
/// Inside a hook scope the follower recalls its cell across rebuilds (a
/// row that keeps its position and velocity through a list change);
/// outside one there is nothing to recall and the value degrades to the
/// plain resolved target — the same honesty `use_transition` shows an
/// anonymous scope.
pub fn use_gated_transition(
    transition: Transition,
    base: Option<Prop<f32>>,
    assignments: Vec<GateAssignment>,
    default: f32,
) -> Prop<f32> {
    let resolve = move || {
        assignments
            .iter()
            .rev()
            .find(|(condition, _)| condition())
            .map(|(_, value)| value.evaluate())
            .unwrap_or_else(|| {
                base.as_ref()
                    .map(Prop::evaluate)
                    .unwrap_or(default)
            })
    };
    match current_scope() {
        Some(scope) => {
            let runtime = Rc::clone(&scope.inner.borrow().runtime);
            let target = Computed::new(runtime, resolve);
            let animated = use_transition(transition, target);
            Prop::Dynamic(Rc::new(move || animated.get()))
        }
        None => Prop::Dynamic(Rc::new(resolve)),
    }
}
