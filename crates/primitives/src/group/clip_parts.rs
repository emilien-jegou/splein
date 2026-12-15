// Responsibility: The clip statements an author wrote, in write order — `clip` states both axes, `clip_x`/`clip_y` one.

use std::rc::Rc;

use riode_core::foundation::ClipAxes;
use riode_core::reactive::prop::{IntoProp, Prop};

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
    ///
    /// The value is a prop rather than a `bool`, so `clip={scrolled}` follows a signal and an arm
    /// (`if @open { clip=true }`) composes with it — an inert arm states nothing about its axis, which
    /// is why the stored prop is `Option<bool>` and not `bool`.
    pub(crate) fn push(
        &mut self,
        axis: ClipAxis,
        gate: &Option<Rc<dyn Fn() -> bool>>,
        value: impl IntoProp<bool>,
    ) {
        let value = value.into_prop();
        // No arm and a constant value is the statement it always was, kept static so an unchanging
        // clip costs no evaluation per frame.
        let constant = !value.is_dynamic();
        let stated = match gate.clone() {
            None if constant => Prop::Static(Some(value.evaluate())),
            None => Prop::dynamic(move || Some(value.evaluate())),
            Some(condition) => Prop::dynamic(move || condition().then(|| value.evaluate())),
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
