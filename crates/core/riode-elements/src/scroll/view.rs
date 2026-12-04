// Single responsibility: High-level ScrollView component assembly and hook state registration.

#![allow(clippy::too_many_arguments)] // Component props intentionally expose the scroll configuration directly.

use super::clamp::{ScrollClamp, ScrollGesture};
use super::gesture::scroll_viewport_group;
use super::handle::{use_scroll, OnScroll, ScrollHandle, Scrollbar};
use super::motion::ScrollMotion;
use super::thumb::{scroll_thumb, ThumbArgs};
use super::*;
use crate::view;
use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::flip::use_ref;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Chain, Direction, Size};
use riode_core::reactive::hooks::{
    current_scope, next_slot, no_scope, recall_value, remember_value, HookScope,
};
use riode_core::reactive::{use_signal, Signal};
use riode_macros::component;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The four signals one viewport publishes: the offset it is showing, the bound it can move over, the
/// speed it is moving at, and where its thumb sits.
pub(super) struct ScrollSignals {
    pub(super) offset: Signal<f32>,
    pub(super) max: Signal<f32>,
    pub(super) velocity: Signal<f32>,
    pub(super) thumb_pos: Signal<f32>,
    pub(super) thumb_size: Signal<f32>,
    pub(super) thumb_travel: Signal<f32>,
    pub(super) thumb_op: Signal<f32>,
}

impl ScrollSignals {
    /// Allocates the published signals in one fixed hook order, so a rebuild recalls them by slot.
    ///
    /// `offset` is the caller's when the app supplied one — a view may publish into a signal the app
    /// already owns — but the slot is allocated either way, or the order would depend on a prop. The
    /// bound and the speed always come from the handle: they are the motion's, not the view's.
    pub(super) fn use_signals(offset: Option<Signal<f32>>, handle: &ScrollHandle) -> Self {
        let own_offset = use_signal(0.0f32);
        Self {
            offset: offset.unwrap_or(own_offset),
            max: handle.max,
            velocity: handle.velocity,
            thumb_pos: use_signal(0.0f32),
            thumb_size: use_signal(0.0f32),
            thumb_travel: use_signal(0.0f32),
            thumb_op: use_signal(0.0f32),
        }
    }
}

pub(super) struct ClampArgs<'a> {
    pub(super) direction: Direction,
    pub(super) motion: Rc<RefCell<ScrollMotion>>,
    pub(super) signals: &'a ScrollSignals,
    pub(super) bounce: bool,
    pub(super) viewport: &'a ElementRef,
    pub(super) content: &'a ElementRef,
    pub(super) scrollbar: Scrollbar,
    pub(super) on_scroll: Option<OnScroll>,
    pub(super) hovered: &'a Rc<Cell<bool>>,
}

pub(super) fn install_clamp(scope: &HookScope, args: ClampArgs<'_>) {
    let ClampArgs {
        direction,
        motion,
        signals,
        bounce,
        viewport,
        content,
        scrollbar,
        on_scroll,
        hovered,
    } = args;
    let slot = next_slot(scope);
    let existing = scope
        .is_stable()
        .then(|| recall_value::<Rc<ScrollClamp>>(scope, slot))
        .flatten();
    if let Some(cell) = existing {
        cell.ensure_ticker(false);
        return;
    }
    let cell = Rc::new(ScrollClamp {
        direction,
        motion,
        offset: signals.offset,
        velocity: signals.velocity,
        max: signals.max,
        bounce,
        viewport: viewport.clone(),
        content: content.clone(),
        thumb_pos: signals.thumb_pos,
        thumb_size: signals.thumb_size,
        thumb_travel: signals.thumb_travel,
        thumb_op: signals.thumb_op,
        idle: Cell::new(f32::INFINITY),
        thumbs: scrollbar != Scrollbar::Hidden,
        on_scroll,
        last_emitted: Cell::new(f32::NAN),
        last_max: Cell::new(0.0),
        last_op: Cell::new(0.0),
        reveal: Cell::new(0.0),
        primed: Cell::new(false),
        hovered: Rc::clone(hovered),
        ticker_generation: Cell::new(None),
    });
    if scope.is_stable() {
        remember_value(scope, slot, &cell);
    }
    cell.ensure_ticker(true);
    scope
        .runtime()
        .borrow_mut()
        .register_post_layout(move |dt| cell.resolve(dt));
}

pub(super) struct ViewportArgs<'a> {
    pub(super) direction: Direction,
    pub(super) signals: &'a ScrollSignals,
    pub(super) content_ref: &'a ElementRef,
    pub(super) children: Vec<Element>,
    pub(super) sticky: Option<Element>,
    pub(super) thumb: Option<ThumbArgs<'a>>,
}

pub(super) fn build_viewport(args: ViewportArgs<'_>) -> Vec<Element> {
    let ViewportArgs {
        direction,
        signals,
        content_ref,
        children,
        sticky,
        thumb,
    } = args;
    let offset = signals.offset;
    let content_group = match direction {
        Direction::Vertical => view! {
            <col absolute=true isolate_children=true scroll_offset_y={offset}
                w={Size::Percent(1.0)} bind_ref={content_ref.clone()}>{children}</col>
        },
        Direction::Horizontal => view! {
            <row absolute=true isolate_children=true scroll_offset_x={offset}
                h={Size::Percent(1.0)} bind_ref={content_ref.clone()}>{children}</row>
        },
    };
    viewport_frame(content_group.into_element(), sticky, thumb)
}

/// The frame every viewport ends in: the scrolled content, the pinned row above it, and the thumb
/// beside it.
///
/// This is the part a regular and a virtual viewport do identically. What they differ in is the
/// content group they hand over — a child list, or a windowed row segment with an explicit extent —
/// and that stays with each caller. `thumb` is `None` for a hidden scrollbar, so the frame never asks
/// why there is no thumb.
pub(super) fn viewport_frame(
    content: Element,
    sticky: Option<Element>,
    thumb: Option<ThumbArgs<'_>>,
) -> Vec<Element> {
    let mut children = vec![content];
    if let Some(pinned) = sticky {
        children.push(view! { <g absolute=true>{pinned}</g> }.into_element());
    }
    if let Some(thumb) = thumb {
        children.push(scroll_thumb(thumb));
    }
    children
}

#[component]
pub fn ScrollView(
    width: Size,
    height: Size,
    direction: Option<Direction>,
    overscroll: Option<f32>,
    offset: Option<Signal<f32>>,
    handle: Option<ScrollHandle>,
    on_scroll: Option<OnScroll>,
    sticky: Option<Element>,
    scrollbar: Option<Scrollbar>,
    thumb_fill: Option<Chain>,
    bounce: Option<bool>,
    snap: Option<ScrollSnap>,
    snap_offset: Option<f32>,
    children: Vec<Element>,
) -> impl IntoElement {
    let direction = direction.unwrap_or(Direction::Vertical);
    let overscroll = overscroll.unwrap_or(DEFAULT_OVERSCROLL);
    let scrollbar = scrollbar.unwrap_or(Scrollbar::Auto);
    let bounce = bounce.unwrap_or(true);
    let snap = snap.unwrap_or(ScrollSnap::None);
    let snap_offset = snap_offset.unwrap_or(0.0);
    let owned = use_scroll(0.0);
    // One handle carries the motion, the offset, the bound and the published viewport, whether the
    // app supplied it or the view made its own.
    let handle = handle.unwrap_or(owned);
    let motion = handle.motion();
    let signals = ScrollSignals::use_signals(offset, &handle);
    let viewport_ref = use_ref();
    let content_ref = use_ref();
    handle.publish_viewport(viewport_ref.clone(), direction);
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let gesture: Rc<ScrollGesture> = memo_cell!(
        scope,
        Rc<ScrollGesture>,
        Rc::new(ScrollGesture {
            start: Cell::new(0.0),
            locked_out: Cell::new(false)
        })
    );
    let hovered: Rc<Cell<bool>> = memo_cell!(scope, Rc<Cell<bool>>, Rc::new(Cell::new(false)));

    install_clamp(
        &scope,
        ClampArgs {
            direction,
            motion: Rc::clone(&motion),
            signals: &signals,
            bounce,
            viewport: &viewport_ref,
            content: &content_ref,
            scrollbar,
            on_scroll,
            hovered: &hovered,
        },
    );

    let thumb = (scrollbar != Scrollbar::Hidden).then(|| ThumbArgs {
        direction,
        motion: &motion,
        gesture: &gesture,
        thumb_fill,
        pos: &signals.thumb_pos,
        size: &signals.thumb_size,
        travel: &signals.thumb_travel,
        op: &signals.thumb_op,
        bounce,
        offset: signals.offset,
        hovered: &hovered,
    });
    let viewport_children = build_viewport(ViewportArgs {
        direction,
        signals: &signals,
        content_ref: &content_ref,
        children,
        sticky,
        thumb,
    });
    scroll_viewport_group(
        width,
        height,
        direction,
        overscroll,
        viewport_ref.clone(),
        &motion,
        &gesture,
        &signals.offset,
        &hovered,
        &viewport_ref,
        &signals.thumb_pos,
        &signals.thumb_size,
        bounce,
        &content_ref,
        snap,
        snap_offset,
        viewport_children,
    )
}
