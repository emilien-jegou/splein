// Responsibility: High-level ScrollView component assembly — props in, one viewport out.

use super::area::install_scroll_area;
use super::axes::ScrollAxes;
use super::clamp::ScrollGesture;
use super::clamp_install::{install_channel_clamps, ChannelClamps, ChannelSignals};
use super::frame::{build_viewport, thumb_args, ThumbSpec, ViewportArgs};
use super::gesture::scroll_viewport_group;
use super::handle::{use_scroll, ScrollHandle, ScrollerStyle};
use super::report::OnScroll;
use super::thumb::ThumbArgs;
use super::*;
use riode_core::dsl::element::Element;
use riode_core::dsl::flip::use_ref;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Chain, Size};
use riode_core::reactive::hooks::{
    current_scope, next_slot, no_scope, recall_value, remember_value,
};
use riode_core::reactive::Signal;
use riode_macros::component;
use std::cell::Cell;
use std::rc::Rc;

/// A scrolling viewport over any content.
///
/// Write it as a tag — `<ScrollView axis="both" handle={scroll}>…</ScrollView>` — or, when the
/// view is built by hand, as a builder: `ScrollViewProps::builder().w(…).children(…).build()`.
/// The positional `ScrollView(…)` call this macro also generates takes one argument per attribute
/// and is the interface the two above lower to, not the spelling to reach for.
#[component]
#[allow(clippy::too_many_arguments)] // Generated prop constructor: one parameter per attribute, named by the DSL.
pub fn ScrollView(
    // `w`/`h`, like every element: a viewport is a box that scrolls, and a box states its extent in
    // the same two letters whether or not it scrolls.
    w: Size,
    h: Size,
    axis: Option<ScrollAxes>,
    overscroll: Option<f32>,
    offset: Option<Signal<f32>>,
    // Both channels' offsets, for `axis="both"`: `offset=` binds the single moving channel and is
    // refused when it is ambiguous, rather than silently binding y.
    offsets: Option<(Signal<f32>, Signal<f32>)>,
    handle: Option<ScrollHandle>,
    on_scroll: Option<OnScroll>,
    sticky: Option<Element>,
    scrollbar: Option<ScrollerStyle>,
    // Opt-outs, spelled as bare flags: `<scroll no-keybinds no-bounce>`. A flag is present or absent,
    // so the *presence* is the statement and there is no `false` to read wrongly.
    no_keybinds: Option<bool>,
    no_bounce: Option<bool>,
    thumb_fill: Option<Chain>,
    snap: Option<ScrollSnap>,
    snap_offset: Option<f32>,
    children: Vec<Element>,
) -> impl IntoElement {
    let axes = axis.unwrap_or(ScrollAxes::Y);
    let overscroll = overscroll.unwrap_or(DEFAULT_OVERSCROLL);
    // A viewport that states nothing inherits the app's answer, which is `Automatic` unless the app
    // said otherwise — so the desktop's own setting has somewhere to land.
    let scrollbar = scrollbar.unwrap_or_else(riode_core::foundation::default_scroller_style);
    let keybinds = !no_keybinds.unwrap_or(false);
    let bounce = !no_bounce.unwrap_or(false);
    let snap = snap.unwrap_or(ScrollSnap::None);
    let snap_offset = snap_offset.unwrap_or(0.0);
    // Always taken, so the hook order never depends on whether the app supplied a handle.
    let owned = use_scroll(0.0);
    let mut handle = handle.unwrap_or(owned);
    if let Some((x, y)) = offsets {
        // Both channels are the app's; the slots above were still taken.
        handle.x.offset = x;
        handle.y.offset = y;
    } else if let Some(supplied) = offset {
        // `offset=` names one signal, so it needs one moving channel. With both or
        // neither, binding one of them was a silent half-wiring: the app's signal read
        // as the other axis's and the third channel was unreachable.
        match (axes.x, axes.y) {
            (false, true) => handle.y.offset = supplied,
            (true, false) => handle.x.offset = supplied,
            _ => tracing::warn!(
                "riode: `offset=` binds one axis; `axis=\"{:?}\"` needs `offsets=(x, y)` instead",
                axes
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
            on_scroll,
            hovered: &hovered,
        },
    );

    let (_, grant) = install_scroll_area(&handle, &viewport_ref, axes);
    let thumbs = build_thumbs(
        axes,
        &handle,
        (&x_signals, &y_signals),
        (&gesture, &hovered),
        (thumb_fill, bounce, scrollbar),
    );
    let (thumb_pos, thumb_size) = if axes.y {
        (y_signals.thumb_pos, y_signals.thumb_size)
    } else {
        (x_signals.thumb_pos, x_signals.thumb_size)
    };
    let viewport_children = build_viewport(ViewportArgs {
        axes,
        x: &handle.x,
        y: &handle.y,
        content_ref: &content_ref,
        children,
        sticky,
        thumbs,
    });
    let viewport = scroll_viewport_group(
        w,
        h,
        axes,
        overscroll,
        viewport_ref.clone(),
        &handle.x,
        &handle.y,
        &gesture,
        &viewport_ref,
        thumb_pos,
        thumb_size,
        bounce,
        &content_ref,
        snap,
        snap_offset,
        viewport_children,
        scrollbar,
        keybinds,
    );
    // The area rides the viewport box itself: everything it contains resolves it, nothing outside
    // does, and no wrapper node re-parents the absolutely positioned content group.
    viewport.provider(grant).into_element()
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
