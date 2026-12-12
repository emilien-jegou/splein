// Responsibility: The viewport frame — the scrolled content group, the pinned row, and the thumbs beside it.

use super::axes::ScrollAxes;
use super::channel::ScrollAxisChannel;
use super::clamp::ScrollGesture;
use super::clamp_install::ChannelSignals;
use super::thumb::{scroll_thumb, ThumbArgs};
use super::imports::*;
use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::{ChildSegment, IntoElement};
use riode_core::foundation::{Chain, Direction, LayoutConfig, Size};
use std::cell::Cell;
use std::rc::Rc;

pub(super) struct ViewportArgs<'a> {
    pub(super) axes: ScrollAxes,
    pub(super) x: &'a ScrollAxisChannel,
    pub(super) y: &'a ScrollAxisChannel,
    pub(super) content_ref: &'a ElementRef,
    /// The viewport box's own children, moved one level in so the chrome beside them stays put.
    pub(super) segments: Vec<ChildSegment>,
    /// The flow vocabulary the author stated on the viewport: it is how the *content* flows.
    pub(super) layout: LayoutConfig,
    pub(super) flow: FlowOverrides,
    pub(super) sticky: Option<Element>,
    pub(super) thumbs: Vec<ThumbArgs<'a>>,
}

/// The scrolled content, wrapped so each enabled channel can translate it.
///
/// The flow is the axis set's main axis, so the same content group serves a page (vertical flow, two
/// offsets) and a strip (horizontal flow, one). Only a vertical viewport forces its content to the
/// viewport's width; a two-axis one leaves both extents intrinsic, because a page that must pan
/// sideways is exactly a page whose content is wider than its viewport.
///
/// The author's flow vocabulary rides in with the children: `gap` written on a viewport states how
/// the viewport's content flows, and the content group is where that is true.
pub(super) fn build_viewport(args: ViewportArgs<'_>) -> Vec<Element> {
    let ViewportArgs {
        axes,
        x,
        y,
        content_ref,
        segments,
        layout,
        flow,
        sticky,
        thumbs,
    } = args;
    let (ox, oy) = (x.offset, y.offset);
    let horizontal = axes.x && !axes.y;
    let mut content: GroupElement = group()
        .absolute(true)
        .isolate_children(true)
        .bind_ref(content_ref.clone())
        .child_segments(segments);
    content.layout = layout;
    content.layout.direction = if horizontal {
        Direction::Horizontal
    } else {
        Direction::Vertical
    };
    content.flow = flow;
    content = match (axes.x, axes.y) {
        (false, true) => content.w(Size::Percent(1.0)).scroll_offset_y(oy),
        (true, false) => content.h(Size::Percent(1.0)).scroll_offset_x(ox),
        (true, true) => content.scroll_offset_x(ox).scroll_offset_y(oy),
        (false, false) => content,
    };
    viewport_frame(content.into_element(), sticky, thumbs)
}

/// The frame every viewport ends in: the scrolled content, the pinned row above it, and a thumb
/// beside it.
///
/// This is the part a regular and a virtual viewport do identically. What they differ in is the
/// content group they hand over — a child list, or a windowed row segment with an explicit extent —
/// and that stays with each caller. A two-axis viewport hands over two thumbs, one per edge.
pub(super) fn viewport_frame(
    content: Element,
    sticky: Option<Element>,
    thumbs: Vec<ThumbArgs<'_>>,
) -> Vec<Element> {
    let mut children = vec![content];
    if let Some(pinned) = sticky {
        children.push(view! { <g absolute=true>{pinned}</g> }.into_element());
    }
    for thumb in thumbs {
        children.push(scroll_thumb(thumb));
    }
    children
}

/// Everything one thumb needs: the channel it maps, and the view's shared gesture cells and look.
pub(super) struct ThumbSpec<'a> {
    pub(super) channel: &'a ScrollAxisChannel,
    pub(super) signals: &'a ChannelSignals,
    pub(super) gesture: &'a Rc<ScrollGesture>,
    pub(super) hovered: &'a Rc<Cell<bool>>,
    pub(super) thumb_fill: Option<Chain>,
    pub(super) bounce: bool,
}

/// One channel's thumb, wired to that channel's motion and published geometry.
pub(super) fn thumb_args(spec: ThumbSpec<'_>) -> ThumbArgs<'_> {
    let ThumbSpec {
        channel,
        signals,
        gesture,
        hovered,
        thumb_fill,
        bounce,
    } = spec;
    ThumbArgs {
        direction: channel.direction,
        motion: &channel.motion,
        gesture,
        thumb_fill,
        pos: &signals.thumb_pos,
        size: &signals.thumb_size,
        travel: &signals.thumb_travel,
        op: &signals.thumb_op,
        w: &signals.thumb_w,
        bounce,
        offset: channel.offset,
        hovered,
    }
}
