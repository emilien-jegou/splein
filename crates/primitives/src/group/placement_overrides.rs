// Responsibility: The placement fields a caller can state live — one `Prop` per field, folded over the static base.

use std::rc::Rc;

use riode_core::foundation::{Anchor, Position};
use riode_core::reactive::prop::{IntoProp, Prop};

/// The placement fields that can hold a live value, one `Prop` each.
///
/// The same shape as [`super::flow_overrides::FlowOverrides`], one group over: `position`, `anchor` and
/// `aspect_ratio` sit on the element as plain values because the style holds them that way, so a live one
/// is a `Prop` folded over that base wherever the layout snapshot is built. The setter composes the arm
/// into the prop, which is why `if @x { anchor=… }` has no `_when` twin of its own.
#[derive(Default, Clone)]
pub(crate) struct PlacementOverrides {
    pub position: Option<Prop<Position>>,
    pub anchor: Option<Prop<Option<Anchor>>>,
    pub aspect_ratio: Option<Prop<Option<f32>>>,
}

/// What the fold answers: the three fields the layout snapshot carries.
pub(crate) struct Placement {
    pub position: Position,
    pub anchor: Option<Anchor>,
    pub aspect_ratio: Option<f32>,
}

impl PlacementOverrides {
    /// The base with every stated field applied.
    ///
    /// An anchor forces `absolute`: a box placed by its anchor and left in the flow would be both, and
    /// the layout would have to pick. The rule lives here rather than in each setter so an arm and a
    /// plain write cannot disagree about it.
    pub(crate) fn resolve(
        &self,
        position: Position,
        anchor: Option<Anchor>,
        aspect_ratio: Option<f32>,
    ) -> Placement {
        let anchor = match &self.anchor {
            Some(prop) => prop.evaluate(),
            None => anchor,
        };
        let position = match (&self.position, anchor.is_some()) {
            (Some(prop), false) => prop.evaluate(),
            _ if anchor.is_some() => Position::Absolute,
            _ => position,
        };
        Placement {
            position,
            anchor,
            aspect_ratio: match &self.aspect_ratio {
                Some(prop) => prop.evaluate(),
                None => aspect_ratio,
            },
        }
    }

    /// Whether any field can move without the calling body running again.
    pub(crate) fn is_live(&self) -> bool {
        self.position.as_ref().is_some_and(Prop::is_dynamic)
            || self.anchor.as_ref().is_some_and(Prop::is_dynamic)
            || self.aspect_ratio.as_ref().is_some_and(Prop::is_dynamic)
    }
}

/// One placement field written under a condition: the arm while it holds, the base while it does not.
///
/// The twin of `flow_overrides::flow_field`, for a slot whose value may itself be absent: an inert arm
/// gives back exactly what the field held, absence included — `if @x { anchor=… }` leaves the box in the
/// flow when the condition is false.
pub(crate) fn placement_field<T: Clone + 'static>(
    gate: &Option<Rc<dyn Fn() -> bool>>,
    current: Option<Prop<T>>,
    base: T,
    value: impl IntoProp<T>,
) -> Option<Prop<T>> {
    let value = value.into_prop();
    let Some(condition) = gate.clone() else {
        return Some(value);
    };
    let base = current.unwrap_or(Prop::Static(base));
    Some(base.when(move || condition(), value))
}
