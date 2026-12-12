// Responsibility: The `<scroll>` assembly — the box an author wrote, the machinery its axis implies, one viewport out.

//! A viewport is a box that states an axis, and the tag is the only door that states one. Everything
//! the axis *implies* — a clip, a band, a damage rule, two channels, thumbs, clamps, keys, snap —
//! is assembled here, at `GroupElement::into_element`, from the box the author wrote.
//!
//! The assembly runs inside a scope of its own, and that is the only reason this file is a
//! `#[component]`: a viewport's gesture cells, clamp tickers and published signals live as long as
//! *its node*, and a hook needs a scope to file them under. Nothing else about it is a component —
//! it is not a call site's tag, it declares no props an author writes, and no spelling reaches it.
//! The tag stays an element, so `gap`, `p`, `text:color`, `role` and `if @hovered` keep meaning
//! exactly what they mean on any other box.

use super::area::install_scroll_area;
use super::axes::ScrollAxes;
use super::axis::ScrollAxis;
use super::bindings::ScrollThumbs;
use super::clamp::ScrollGesture;
use super::clamp_install::{install_channel_clamps, ChannelClamps, ChannelSignals};
use super::frame::{build_viewport, thumb_args, ThumbSpec, ViewportArgs};
use super::gesture::scroll_viewport_group;
use super::handle::{use_scroll, ScrollHandle};
use super::imports::*;
use super::thumb::ThumbArgs;
use super::*;
use riode_core::dsl::element::Element;
use riode_core::dsl::flip::use_ref;
use riode_core::dsl::IntoElement;
use riode_core::foundation::Chain;
use riode_core::reactive::hooks::{
    current_scope, next_slot, no_scope, recall_value, remember_value,
};
use riode_macros::component;
use std::cell::Cell;
use std::rc::Rc;

/// Assembles the viewport a `<scroll>` box describes.
///
/// The one entry point: a group that states an axis is a viewport, so `into_element` hands it here
/// and never reaches `into_def` directly. The interior boxes this builds call `into_def` themselves
/// — a viewport that assembled its own chrome would be the machine eating its own tail.
pub(crate) fn assemble(box_: GroupElement) -> Element {
    Viewport(box_)
}

/// A scrolling viewport over any content: the machine behind `<scroll axis=…>`.
///
/// Private on purpose. The tag an author writes is the box; this is what the box becomes.
#[component]
fn Viewport(box_: GroupElement) -> impl IntoElement {
    let mut group = box_;
    // Everything the box said about the machine, and nothing about itself: the width, the padding,
    // the run style and the paint stay on the box and are not read here.
    let options = group.viewport.clone().unwrap_or_default();
    let axes = ScrollAxes::from(group.scroll.unwrap_or(ScrollAxis::None));
    let scrollbar = options.scroller_style();
    let keybinds = options.keybinds;
    let bounce = options.bounce;
    let snap = options.snap_mode();
    let snap_offset = options.snap_padding();
    // Always taken, so the hook order never depends on whether the app supplied a handle.
    let owned = use_scroll(0.0);
    let mut handle = options.handle.clone().unwrap_or(owned);
    if let Some((x, y)) = options.offsets {
        handle.x.offset = x;
        handle.y.offset = y;
    } else if let Some(supplied) = options.offset {
        // `offset=` names one signal, so it needs one moving channel. With both or neither,
        // binding one of them was a silent half-wiring: the app's signal read as the other axis's
        // and the third channel was unreachable.
        match (axes.x, axes.y) {
            (false, true) => handle.y.offset = supplied,
            (true, false) => handle.x.offset = supplied,
            _ => tracing::warn!(
                "riode: `offset=` binds one axis; `axis={:?}` needs `offsets=(x, y)` instead",
                group.scroll
            ),
        }
    }
    let x_signals = ChannelSignals::use_signals();
    let y_signals = ChannelSignals::use_signals();
    let viewport_ref = use_ref();
    let content_ref = use_ref();
    handle.publish_viewport(viewport_ref.clone(), axes);
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let gesture: Rc<ScrollGesture> =
        memo_cell!(scope, Rc<ScrollGesture>, Rc::new(ScrollGesture::new()));
    // Whether the pointer is over a *bar* — the one thing that keeps an overlay visible and makes it
    // grabbable. The viewport's own hover is deliberately not wired to it: a pointer resting on the
    // content has to let the overlay fade, or the bar reads as permanently shown.
    let hovered: Rc<Cell<bool>> = memo_cell!(scope, Rc<Cell<bool>>, Rc::new(Cell::new(false)));

    install_channel_clamps(
        &scope,
        ChannelClamps {
            axes,
            handle: &handle,
            x: &x_signals,
            y: &y_signals,
            bounce,
            viewport: &viewport_ref,
            content: &content_ref,
            scrollbar,
            on_scroll: options.on_scroll.clone(),
            hovered: &hovered,
        },
    );

    let (_, grant) = install_scroll_area(&handle, &viewport_ref, axes);
    let thumbs = build_thumbs(
        axes,
        &handle,
        (&x_signals, &y_signals),
        (&gesture, &hovered),
        (options.thumb_fill.clone(), bounce, scrollbar),
    );
    // Both lanes, not the leading one: a click is paged by the bar it landed on (bindings.rs).
    let thumb_pairs = ScrollThumbs::new(
        (x_signals.thumb_pos, x_signals.thumb_size),
        (y_signals.thumb_pos, y_signals.thumb_size),
    );
    // The content is the box's own children, moved one level in so the chrome beside them — the
    // pinned row and the thumbs — does not travel with them. The box's *flow* vocabulary travels
    // with them too: `gap` on a viewport states how the viewport's content flows, which is what the
    // content group is.
    let segments = std::mem::take(&mut group.child_segments);
    let flow = std::mem::take(&mut group.flow);
    let layout = std::mem::take(&mut group.layout);
    let viewport_children = build_viewport(ViewportArgs {
        axes,
        x: &handle.x,
        y: &handle.y,
        content_ref: &content_ref,
        segments,
        layout,
        flow,
        sticky: options.sticky.clone(),
        thumbs,
    });
    let viewport = scroll_viewport_group(
        group,
        axes,
        viewport_ref.clone(),
        &handle.x,
        &handle.y,
        &gesture,
        &viewport_ref,
        thumb_pairs,
        options.track_click(),
        bounce,
        &content_ref,
        snap,
        snap_offset,
        viewport_children,
        scrollbar,
        keybinds,
    );
    // The area rides the viewport box itself: everything it contains resolves it, nothing outside
    // does, and no wrapper node re-parents the absolutely positioned content group. The box leaves
    // through `into_def` because `into_element` is what would assemble this viewport again.
    viewport.provider(grant).into_def().into_element()
}

/// One thumb per enabled channel: a page gets the right-hand bar and the bottom one, a strip gets
/// whichever edge its axis lands on.
fn build_thumbs<'a>(
    axes: ScrollAxes,
    handle: &'a ScrollHandle,
    signals: (&'a ChannelSignals, &'a ChannelSignals),
    cells: (&'a Rc<ScrollGesture>, &'a Rc<Cell<bool>>),
    look: (Option<Chain>, bool, ScrollerStyle),
) -> Vec<ThumbArgs<'a>> {
    let (x_signals, y_signals) = signals;
    let (gesture, hovered) = cells;
    let (thumb_fill, bounce, scrollbar) = look;
    if !scrollbar.shown() {
        return Vec::new();
    }
    let mut thumbs = Vec::new();
    if axes.x {
        thumbs.push(thumb_args(ThumbSpec {
            channel: &handle.x,
            signals: x_signals,
            gesture,
            hovered,
            thumb_fill: thumb_fill.clone(),
            bounce,
        }));
    }
    if axes.y {
        thumbs.push(thumb_args(ThumbSpec {
            channel: &handle.y,
            signals: y_signals,
            gesture,
            hovered,
            thumb_fill,
            bounce,
        }));
    }
    thumbs
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod view_tests;
