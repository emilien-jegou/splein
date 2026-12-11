// Responsibility: The drag-value spec — the value `drag!` builds and `use_drag` consumes — so a
// drag's five decisions have names instead of positions.

use crate::drag_value::DragAxis;
use riode_core::anim::Transition;

/// What a drag decides before it runs.
///
/// This is the record the five-argument `use_drag_value` used to spell
/// positionally, where `vec![]`, `None` and `true` each meant something
/// different and nothing said which. Two spellings reach it, and both are real:
///
/// ```ignore
/// // the grammar, parsed at build time
/// let spec = drag!("x snap=0,110,220 elastic=0.15 momentum");
///
/// // the record and its chain, checked by the compiler at the call site
/// let spec = DragSpec::default()
///     .snap([0.0, 110.0, 220.0])
///     .elastic(0.15)
///     .momentum();
/// ```
///
/// The fields are public on purpose: a spec is a value, so it can be stored, passed,
/// compared and defaulted like one, and a caller assembling it from live data does
/// not go through a string to do it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DragSpec {
    /// The transition a release coasts through. `None` is the snappy spring —
    /// the shape every drag had before this type existed.
    pub transition: Option<Transition>,
    /// Which axis is read.
    pub axis: DragAxis,
    /// Points, in value coordinates, a release glides to.
    pub snap: Vec<f32>,
    /// The range the value is held inside, low first.
    pub bounds: Option<(f32, f32)>,
    /// Whether a release coasts with the gesture's velocity.
    pub momentum: bool,
    /// Overshoot allowed past a bound, as a fraction of the bounded range.
    ///
    /// `0.0` — the default — clamps hard, so a spec that does not mention
    /// elasticity cannot change the behaviour of a drag written before the
    /// grammar existed. See [`DragValue`](crate::drag_value::DragValue) for how
    /// the give is shaped.
    pub elastic: f32,
}

impl DragSpec {
    /// The axis this drag reads.
    pub fn axis(mut self, axis: DragAxis) -> Self {
        self.axis = axis;
        self
    }

    /// The points a release glides to, in value coordinates.
    pub fn snap(mut self, points: impl IntoIterator<Item = f32>) -> Self {
        self.snap = points.into_iter().collect();
        self
    }

    /// The range the value is held inside.
    pub fn bounds(mut self, low: f32, high: f32) -> Self {
        self.bounds = Some((low, high));
        self
    }

    /// Overshoot allowed past a bound, as a fraction of the bounded range.
    pub fn elastic(mut self, overshoot: f32) -> Self {
        self.elastic = overshoot;
        self
    }

    /// Coasts on release with the gesture's velocity.
    pub fn momentum(mut self) -> Self {
        self.momentum = true;
        self
    }

    /// The transition a release coasts through.
    pub fn transition(mut self, transition: Transition) -> Self {
        self.transition = Some(transition);
        self
    }
}

/// The drag grammar, as a value: [`FromStr`](std::str::FromStr) is the run-time
/// twin of `drag!`, and produces exactly the spec the macro would.
impl From<riode_primitives_grammar::drag::Spec> for DragSpec {
    fn from(spec: riode_primitives_grammar::drag::Spec) -> Self {
        Self {
            transition: spec.transition.map(Transition::from_spec),
            axis: match spec.axis {
                riode_primitives_grammar::drag::Axis::X => DragAxis::X,
                riode_primitives_grammar::drag::Axis::Y => DragAxis::Y,
            },
            snap: spec.snap,
            bounds: spec.bounds,
            momentum: spec.momentum,
            elastic: spec.elastic,
        }
    }
}

impl std::str::FromStr for DragSpec {
    type Err = riode_grammar::Error;

    /// Parses the drag vocabulary documented on `riode_primitives_grammar::drag::parse`.
    /// Use this for a spec that only exists at run time — a config file, a
    /// remembered preference. A literal belongs in `drag!`, which fails the
    /// build instead of the boot.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        riode_primitives_grammar::drag::parse(s).map(Self::from)
    }
}

#[cfg(test)]
#[path = "drag_spec_tests.rs"]
mod drag_spec_tests;
