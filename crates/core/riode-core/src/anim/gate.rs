// Responsibility: The gated follower — a transition chasing whichever gate is active.

use std::rc::Rc;

use super::imports::*;
use super::transition::Transition;

/// One gate: the condition that activates it, and the value it drives while active.
type GateAssignment = (Rc<dyn Fn() -> bool>, Prop<f32>);

/// A transition plus the gates it follows — a follower written as a chain, ended by
/// [`Gates::bind`].
///
/// This is what `transition=` on an element routes its gated prop changes through: with a
/// transition armed, a `x_when(…)` / `y_when(…)` assignment animates instead of snapping.
///
/// The resolution rule is *the last active gate wins, else the fallback*. Deactivating a
/// gate therefore animates home for free — the target drops back to the fallback and the
/// follower retargets from wherever it is (retarget, never restart), so nothing snaps and
/// nothing replays.
///
/// The chain is the fix for the call it replaces, which took four positional arguments and a
/// `Vec` of tuples: a pair stops being a tuple and starts being a sentence.
///
/// ```ignore
/// let track = Spring::snappy().gates(0.0).gate(hovered, 0.0).gate(pressed, 6.0).bind();
/// ```
pub struct Gates {
    transition: Transition,
    fallback: Prop<f32>,
    gates: Vec<GateAssignment>,
}

impl Transition {
    /// Opens a gate chain: `fallback` is where the value rests while no gate is active.
    ///
    /// Nothing is allocated here, so a chain that is read and dropped costs nothing; the
    /// hook slot is claimed by [`Gates::bind`], the verb for "this value lives with this
    /// node".
    pub fn gates(self, fallback: impl IntoProp<f32>) -> Gates {
        Gates {
            transition: self,
            fallback: fallback.into_prop(),
            gates: Vec::new(),
        }
    }
}

impl Gates {
    /// Adds one gate: while `condition` holds, the follower chases `value`.
    ///
    /// Gates are ordered and the *last* active one wins, so a chain reads as a priority
    /// list with the most specific case last.
    pub fn gate(
        self,
        condition: impl Fn() -> bool + 'static,
        value: impl IntoProp<f32>,
    ) -> Self {
        let condition: Rc<dyn Fn() -> bool> = Rc::new(condition);
        self.gate_all([(condition, value.into_prop())])
    }

    /// Adds gates that are already `(condition, value)` pairs.
    ///
    /// The bulk form exists for a builder that holds its conditional assignments as data
    /// rather than as chain calls — the element's `x_when` list — so the same resolution
    /// rule has one implementation instead of two. Conditions are shared, not re-wrapped.
    pub fn gate_all(mut self, gates: impl IntoIterator<Item = GateAssignment>) -> Self {
        self.gates.extend(gates);
        self
    }

    /// Ends the chain: the animated value, recalled across rebuilds.
    ///
    /// Inside a hook scope the follower keeps its cell, so a row that keeps its position and
    /// velocity through a list change simply retargets. Outside one there is nothing to
    /// recall and the value degrades to the plain resolved target — the same honesty
    /// [`Transition::bind`] shows an anonymous scope.
    pub fn bind(self) -> Prop<f32> {
        let Gates {
            transition,
            fallback,
            gates,
        } = self;
        let resolve = move || {
            gates
                .iter()
                .rev()
                .find(|(condition, _)| condition())
                .map(|(_, value)| value.evaluate())
                .unwrap_or_else(|| fallback.evaluate())
        };
        match current_scope() {
            Some(scope) => {
                let runtime = Rc::clone(&scope.inner.borrow().runtime);
                let target = Computed::new(runtime, resolve);
                let animated = transition.bind(target);
                Prop::Dynamic(Rc::new(move || animated.get()))
            }
            None => Prop::Dynamic(Rc::new(resolve)),
        }
    }
}
