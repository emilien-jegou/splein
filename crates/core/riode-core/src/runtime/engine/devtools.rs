// Responsibility: The inspector's one write — pinning an axis on a keyed view, behind `devtools`.

// A tool can already *read* every axis (`HasAxes::AXES` and `Axes::get` are public), so an editor
// can show a variant switcher and cannot move it. This is the missing half.
//
// It is a door, not a second implementation: the write is `write_axis_bit`, the one the input router
// calls for a real pointer — so a pinned hover and a hovered pointer produce the same bits, the same
// dirty flag, and the same next frame. A door that handed out `Axes` and let the caller `set` a bit
// would skip the invalidation the polled conditions rely on, which is why the item's proposed
// spelling (`engine.axes_mut(key)`) is not the shape that shipped.
//
// Behind `devtools`, and nowhere else: nothing in a release build can pin a state the user did not
// produce, and the flag is one Cargo feature rather than a runtime switch nobody could audit.

use super::imports::*;
use super::Engine;

/// The router-written axes a tool may pin.
///
/// Three, not five: `disabled` and `selected` are latches an element sets about itself (a group's
/// own `set_disabled`), not states a pointer produces, so previewing them is a different question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DevAxis {
    /// The pointer is over the view.
    Hovered,
    /// The view is being pressed.
    Pressed,
    /// The view has keyboard focus.
    Focused,
}

impl DevAxis {
    /// The router target this previews.
    const fn target(self) -> AxisTarget {
        match self {
            Self::Hovered => AxisTarget::Hovered,
            Self::Pressed => AxisTarget::Pressed,
            Self::Focused => AxisTarget::Focused,
        }
    }
}

impl Engine {
    /// Pins (or clears) one of a keyed view's declared axes, as if the pointer had done it.
    ///
    /// Returns whether the bit moved: a key no node carries, or an axis the element's `AXES` does
    /// not declare, is a `false` rather than a panic — a preview tool asks about nodes it was handed
    /// by the inspector, and a stale key is a normal event, not a programming error.
    pub fn pin_axis(&mut self, key: impl Into<Key>, axis: DevAxis, on: bool) -> bool {
        let key = key.into();
        let Some(id) = self.scheduler.arena.node_for_key(&key) else {
            return false;
        };
        write_axis_bit(&mut self.scheduler.arena, id, axis.target(), on)
    }
}
