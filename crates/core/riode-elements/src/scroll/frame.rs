// Responsibility: The viewport frame — the scrolled content group, the pinned row, and the thumbs beside it.

use super::axes::ScrollAxes;
use super::channel::ScrollAxisChannel;
use super::clamp::ScrollGesture;
use super::clamp_install::ChannelSignals;
use super::thumb::{scroll_thumb, ThumbArgs};
use super::imports::*;
use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Chain, Size};
use std::cell::Cell;
use std::rc::Rc;

pub(super) struct ViewportArgs<'a> {
    pub(super) axes: ScrollAxes,
    pub(super) x: &'a ScrollAxisChannel,
    pub(super) y: &'a ScrollAxisChannel,
    pub(super) content_ref: &'a ElementRef,
    pub(super) children: Vec<Element>,
    pub(super) sticky: Option<Element>,
    pub(super) thumbs: Vec<ThumbArgs<'a>>,
}

/// The scrolled content, wrapped so each enabled channel can translate it.
///
/// The flow is the axis set's main axis, so the same content group serves a page (vertical flow, two
/// offsets) and a strip (horizontal flow, one). Only a vertical viewport forces its content to the
/// viewport's width; a two-axis one leaves both extents intrinsic, because a page that must pan
/// sideways is exactly a page whose content is wider than its viewport.
pub(super) fn build_viewport(args: ViewportArgs<'_>) -> Vec<Element> {
    let ViewportArgs {
        axes,
        x,
        y,
        content_ref,
        children,
        sticky,
        thumbs,
    } = args;
    let (ox, oy) = (x.offset, y.offset);
    let content_group = match (axes.x, axes.y) {
        (false, true) => view! {
            <col absolute=true isolate-children=true scroll-offset-y=oy
                w={Size::Percent(1.0)} bind-ref={content_ref.clone()}>{children}</col>
        },
        (true, false) => view! {
            <row absolute=true isolate-children=true scroll-offset-x=ox
                h={Size::Percent(1.0)} bind-ref={content_ref.clone()}>{children}</row>
        },
        (true, true) => view! {
            <col absolute=true isolate-children=true scroll-offset-x=ox scroll-offset-y=oy
                bind-ref={content_ref.clone()}>{children}</col>
        },
        (false, false) => view! {
            <col absolute=true isolate-children=true bind-ref={content_ref.clone()}>{children}</col>
        },
    };
    viewport_frame(content_group.into_element(), sticky, thumbs)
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
