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
        camera: None,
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

/// A window holding one popup, built by reconciling the real tag — for the probes that have to run a
/// *pass* over it (layout, hit, compile).
///
/// Reconcile rather than a hand-written `LayoutNode`: a probe that mirrors the fields it thinks the
/// element writes is a probe that agrees with itself. Two of them did, and both missed a backdrop
/// sitting on top of the menu it belongs to, because neither had the `is_overlay` the element had.
#[cfg(test)]
pub(crate) mod probe {
    use super::super::super::app::popup::PopupAnchor;
    use super::super::super::app::window::{WindowId, Windows};
    use super::super::super::reactive::ReactiveRuntime;
    use super::super::children::ChildSegment;
    use super::super::container_def::ContainerDef;
    use super::super::element::{Element, IntoElement};
    use super::super::imports::*;
    use super::super::popup;
    use super::super::reconcile_ctx::ReconcileCtx;
    use super::super::super::foundation::{ClipAxes, Size, Sizing};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The tree a popup draws itself in: a window-sized root, the tag, and the two ids a probe reads.
    pub(crate) struct Window {
        pub arena: TreeArena,
        pub root: NodeId,
        pub page: NodeId,
        pub marker: NodeId,
        pub backdrop: Option<NodeId>,
        pub content: NodeId,
    }

    /// One dismissible menu anchored at `(40, 16)`, in a window with no popup surface to give it.
    pub(crate) fn menu() -> Window {
        let windows = Rc::new(Windows::new());
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().set_windows(Rc::clone(&windows));
        runtime.borrow_mut().set_window_id(WindowId::MAIN);
        runtime.borrow_mut().begin_build_window();

        let root = Element::new(ContainerDef {
            camera: None,
            width: Some(Sizing::of(Size::fill())),
            height: Some(Sizing::of(Size::fill())),
            ..ContainerDef::default()
        });
        // A menu's content as an author writes it: one box filling the popup. An empty element would
        // be 0×0 — correct for a probe that only counts children, and useless for one that asks where
        // anything is or what is under the pointer.
        let items = Element::new(ContainerDef {
            camera: None,
            width: Some(Sizing::of(Size::fill())),
            height: Some(Sizing::of(Size::fill())),
            ..ContainerDef::default()
        });
        let menu = popup::build()
            .anchor(PopupAnchor::Rect {
                x: 40.0,
                y: 16.0,
                w: 120.0,
                h: 28.0,
            })
            .w(240)
            .h(180)
            .dismiss(|| {})
            .child_segments(vec![ChildSegment::Static(vec![items])])
            .into_element();

        // A page beside the menu, so "the popup paints above the page" has something to be above.
        let page = Element::new(ContainerDef {
            camera: None,
            height: Some(Sizing::of(Size::Fixed(200.0))),
            clip: ClipAxes::BOTH,
            ..ContainerDef::default()
        });

        let mut arena = TreeArena::default();
        let mut router = SubscriberRouter::new();
        let root_id = {
            let mut ctx = ReconcileCtx::new(&runtime, &mut arena, &mut router);
            let root_id = root.reconcile(&mut ctx, None);
            let page = page.reconcile(&mut ctx, None);
            let marker = menu.reconcile(&mut ctx, None);
            arena.set_children(root_id, vec![page, marker]);
            root_id
        };
        let page = arena.children(root_id)[0];
        let marker = arena.children(root_id)[1];
        let children = arena.children(marker);
        Window {
            root: root_id,
            page,
            marker,
            backdrop: children.first().copied(),
            content: *children.last().expect("the popup holds its content"),
            arena,
        }
    }
}
