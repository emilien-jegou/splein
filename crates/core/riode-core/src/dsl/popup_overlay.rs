// Responsibility: The two boxes an inside-the-window popup is made of — the box it is drawn in, and
// the full-window box under it that a press outside lands on.

//! A popup with a surface of its own needs neither: the compositor places it, and its grab takes it
//! away. Without one the tag draws itself — [`place`] says where, [`backdrop`] says what a press that
//! misses it means — so a menu behaves the same on both kinds of host, minus the window edge only a
//! surface can cross.

use super::super::app::popup::PopupSide;
use super::container_def::ContainerDef;
use super::core_props::CoreProps;
use super::element::Element;
use super::imports::*;
use super::placement::Placement;
use std::rc::Rc;

/// The whole window under the content, so a press anywhere else dismisses the popup.
///
/// A surface gets this from the compositor: a grab means *a press elsewhere takes this away*, and
/// it also means the page underneath does not act on that press. Without a surface there is
/// nobody to ask, so the same contract is a box — `fixed` at the window origin, filling it,
/// painting nothing, and claiming the press (`Propagation::Stop`) after running the app's
/// `dismiss=`. It is added *before* the content, so the content paints over it and keeps its own
/// hits; a press that lands on the content never reaches this.
///
/// Only when the tag both can dismiss and is not `passive`: a tooltip must not swallow the
/// pointer it is describing, and a menu without `dismiss=` has told nobody it wants to close.
pub(super) fn backdrop(dismiss: &Rc<dyn Fn()>) -> Element {
    let dismiss = Rc::clone(dismiss);
    let handlers = HandlerSet {
        pointer_down: Handler::new(move |_event: &PointerEvent| {
            (dismiss)();
            Propagation::Stop
        }),
        ..HandlerSet::default()
    };
    let fill = Sizing::of(Size::fill());
    Element::new(ContainerDef {
        // Behind its own menu, above the page. `z = -1` is not decoration: a `fixed` child paints
        // *after* its parent's flow content, whatever the document order says — the stacking walk
        // splits children into above/flow/below and visits them in that order — so a backdrop at
        // `z = 0` covers the menu it belongs to, and a click on an item would dismiss the menu.
        //
        // `is_overlay` is deliberately **not** set, and that is the subtle half: `paint_layer` lifts an
        // overlay node to `z.max(OVERLAY)`, so the flag would take this box straight back above the
        // content and make the negative level a decoration. It does not need lifting — it is inside
        // the popup's box, and *that* box is the overlay, so the whole context including this child
        // still paints after the page.
        core: CoreProps {
            z: -1,
            ..CoreProps::ZERO
        },
        width: Some(fill),
        height: Some(fill),
        handlers,
        placement: placement(Position::Fixed),
        ..ContainerDef::default()
    })
}

/// A placement pinned to the window and stating no coordinates of its own.
///
/// Its own function because it is the whole of "this box is not in the flow" — the backdrop and the
/// popup's own box both want it, and one of them would otherwise carry a struct literal in its body.
pub(super) fn placement(position: Position) -> Placement {
    Placement {
        position,
        ..Placement::default()
    }
}

/// Where an overlay version of a popup starts, from its anchor's rect.
///
/// The surface version states the same three facts to a `positioner` and lets the compositor flip and
/// slide; here there is nobody to ask, so the box goes where it was told and stays inside nothing.
pub(super) fn origin(
    (x, y, w, h): (f32, f32, f32, f32),
    side: PopupSide,
    (dx, dy): (f32, f32),
    (width, height): (u32, u32),
) -> (f32, f32) {
    let (width, height) = (width as f32, height as f32);
    match side {
        PopupSide::Below => (x + dx, y + h + dy),
        PopupSide::Above => (x + dx, y - height - dy),
        PopupSide::Right => (x + w + dx, y + dy),
        PopupSide::Left => (x - width - dx, y + dy),
    }
}

#[cfg(test)]
#[path = "popup_overlay_tests.rs"]
mod popup_overlay_tests;
