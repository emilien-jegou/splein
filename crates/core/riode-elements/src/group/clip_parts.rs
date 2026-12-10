// Responsibility: The clip statements an author wrote, in write order — `clip` states both axes, `clip_x`/`clip_y` one.

use std::rc::Rc;

use riode_core::foundation::ClipAxes;
use riode_core::reactive::prop::Prop;

/// Which axes one statement is about.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ClipAxis {
    Both,
    X,
    Y,
}

/// The clip as it was written: one statement per name, folded in the order the author wrote them.
///
/// `ClipAxes` is a `Copy + Eq + Hash` foundation value the hit test compares, so it carries no rank and
/// no "unstated" — the precedence lives here, as *order*, which is what `clip=… clip_x=…` means and what
/// an arm makes necessary (an inert arm states nothing about its axis, rather than stating `false`).
#[derive(Default, Clone)]
pub(crate) struct ClipParts {
    parts: Vec<(ClipAxis, Prop<Option<bool>>)>,
}

impl ClipParts {
    /// Records one statement, composing the arm when a condition is in force.
    pub(crate) fn push(&mut self, axis: ClipAxis, gate: &Option<Rc<dyn Fn() -> bool>>, value: bool) {
        let stated = match gate.clone() {
            None => Prop::Static(Some(value)),
            Some(condition) => Prop::dynamic(move || condition().then_some(value)),
        };
        self.parts.push((axis, stated));
    }

    /// The base with every statement applied, later ones winning on the axes they name.
    pub(crate) fn fold(&self, mut axes: ClipAxes) -> ClipAxes {
        for (axis, part) in &self.parts {
            let Some(on) = part.evaluate() else { continue };
            axes = match axis {
                ClipAxis::Both => ClipAxes::from(on),
                ClipAxis::X => axes.with_axis(true, on),
                ClipAxis::Y => axes.with_axis(false, on),
            };
        }
        axes
    }

    /// Whether any statement can move without the calling body running again.
    pub(crate) fn is_live(&self) -> bool {
        self.parts.iter().any(|(_, part)| part.is_dynamic())
    }
}
