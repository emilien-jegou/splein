// Single responsibility: High-level ScrollView component assembly and hook state registration.

#![allow(clippy::too_many_arguments)] // Component props intentionally expose the scroll configuration directly.

use super::clamp::{ScrollClamp, ScrollGesture};
use super::gesture::{scroll_thumb, scroll_viewport_group};
use super::*;
use crate::g;
use crate::view;
use riode_core::dsl::element::Element;
use riode_core::dsl::flip::use_ref;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Direction, Chain, Size};
use riode_core::reactive::hooks::{
    current_scope, next_slot, no_scope, recall_value, remember_value, HookScope,
};
use riode_core::reactive::use_signal;
use riode_macros::component;
use std::cell::Cell;
use std::rc::Rc;

pub(super) struct ClampArgs<'a> {
    pub(super) direction: Direction,
    pub(super) offset: riode_core::reactive::Signal<f32>,
    pub(super) max: riode_core::reactive::Signal<f32>,
    pub(super) fling: &'a Rc<Cell<f32>>,
    pub(super) held: &'a Rc<Cell<bool>>,
    pub(super) bounce: bool,
    pub(super) viewport: &'a riode_core::dsl::ElementRef,
    pub(super) content: &'a riode_core::dsl::ElementRef,
    pub(super) thumb_pos: riode_core::reactive::Signal<f32>,
    pub(super) thumb_size: riode_core::reactive::Signal<f32>,
    pub(super) thumb_travel: riode_core::reactive::Signal<f32>,
    pub(super) thumb_op: riode_core::reactive::Signal<f32>,
    pub(super) scrollbar: Scrollbar,
    pub(super) on_scroll: Option<OnScroll>,
    pub(super) soft: &'a Rc<Cell<bool>>,
    pub(super) hovered: &'a Rc<Cell<bool>>,
    pub(super) target: Rc<Cell<Option<f32>>>,
}

pub(super) fn install_clamp(scope: &HookScope, args: ClampArgs<'_>) {
    let ClampArgs {
        direction,
        offset,
        max,
        fling,
        held,
        bounce,
        viewport,
        content,
        thumb_pos,
        thumb_size,
        thumb_travel,
        thumb_op,
        scrollbar,
        on_scroll,
        soft,
        hovered,
        target,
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
        offset,
        max,
        fling: Rc::clone(fling),
        held: Rc::clone(held),
        bounce,
        viewport: viewport.clone(),
        content: content.clone(),
        thumb_pos,
        thumb_size,
        thumb_travel,
        thumb_op,
        idle: Cell::new(f32::INFINITY),
        thumbs: scrollbar != Scrollbar::Hidden,
        on_scroll,
        last_emitted: Cell::new(f32::NAN),
        last_max: Cell::new(0.0),
        last_op: Cell::new(0.0),
        reveal: Cell::new(0.0),
        primed: Cell::new(false),
        was_beyond: Cell::new(false),
        soft: Rc::clone(soft),
        hovered: Rc::clone(hovered),
        target,
        target_velocity: Cell::new(0.0),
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

pub(super) struct ThumbArgs<'a> {
    pub(super) offset: riode_core::reactive::Signal<f32>,
    pub(super) max: riode_core::reactive::Signal<f32>,
    pub(super) fling: &'a Rc<Cell<f32>>,
    pub(super) held: &'a Rc<Cell<bool>>,
    pub(super) thumb_fill: Option<Chain>,
    pub(super) pos: &'a riode_core::reactive::Signal<f32>,
    pub(super) size: &'a riode_core::reactive::Signal<f32>,
    pub(super) travel: &'a riode_core::reactive::Signal<f32>,
    pub(super) op: &'a riode_core::reactive::Signal<f32>,
    pub(super) bounce: bool,
    pub(super) soft: &'a Rc<Cell<bool>>,
    pub(super) hovered: &'a Rc<Cell<bool>>,
}

pub(super) struct ViewportArgs<'a> {
    pub(super) direction: Direction,
    pub(super) offset: riode_core::reactive::Signal<f32>,
    pub(super) content_ref: &'a riode_core::dsl::ElementRef,
    pub(super) children: Vec<Element>,
    pub(super) sticky: Option<Element>,
    pub(super) scrollbar: Scrollbar,
    pub(super) thumb: ThumbArgs<'a>,
}

pub(super) fn build_viewport(args: ViewportArgs<'_>) -> Vec<Element> {
    let ViewportArgs {
        direction,
        offset,
        content_ref,
        children,
        sticky,
        scrollbar,
        thumb,
    } = args;
    let content_group = match direction {
        Direction::Vertical => view! {
            <g absolute=true isolate_children=true col scroll_offset_y={offset}
                w={Size::Percent(1.0)} bind_ref={content_ref.clone()}>{children}</g>
        },
        Direction::Horizontal => view! {
            <g absolute=true isolate_children=true row scroll_offset_x={offset}
                h={Size::Percent(1.0)} bind_ref={content_ref.clone()}>{children}</g>
        },
    };
    viewport_frame(
        content_group.into_element(),
        direction,
        sticky,
        (scrollbar != Scrollbar::Hidden).then_some(thumb),
    )
}

/// The frame every viewport ends in: the scrolled content, the pinned row above it, and the
/// thumb beside it.
///
/// This is the part a regular and a virtual viewport do identically. What they differ in is the
/// content group they hand over — a child list, or a windowed row segment with an explicit
/// extent — and that stays with each caller. `thumb` is `None` for a hidden scrollbar, so the
/// frame never asks why there is no thumb.
pub(super) fn viewport_frame(
    content: Element,
    direction: Direction,
    sticky: Option<Element>,
    thumb: Option<ThumbArgs<'_>>,
) -> Vec<Element> {
    let mut viewport_children = vec![content];
    if let Some(pinned) = sticky {
        viewport_children.push(view! { <g absolute=true>{pinned}</g> }.into_element());
    }
    if let Some(thumb) = thumb {
        viewport_children.push(scroll_thumb(
            direction,
            &thumb.offset,
            &thumb.max,
            thumb.fling,
            thumb.held,
            thumb.thumb_fill,
            thumb.pos,
            thumb.size,
            thumb.travel,
            thumb.op,
            thumb.bounce,
            thumb.soft,
            thumb.hovered,
        ));
    }
    viewport_children
}

#[component]
pub fn ScrollView(
    width: Size,
    height: Size,
    direction: Option<Direction>,
    overscroll: Option<f32>,
    offset: Option<riode_core::reactive::Signal<f32>>,
    handle: Option<ScrollHandle>,
    on_scroll: Option<OnScroll>,
    sticky: Option<Element>,
    scrollbar: Option<Scrollbar>,
    thumb_fill: Option<Chain>,
    bounce: Option<bool>,
    children: Vec<Element>,
) -> impl IntoElement {
    let direction = direction.unwrap_or(Direction::Vertical);
    let overscroll = overscroll.unwrap_or(DEFAULT_OVERSCROLL);
    let scrollbar = scrollbar.unwrap_or(Scrollbar::Auto);
    let bounce = bounce.unwrap_or(true);
    let owned = use_scroll(0.0);
    // One handle carries offset, max, the smooth-scroll target and the published viewport,
    // whether the app supplied it or the view made its own.
    let handle = handle.unwrap_or(owned);
    let offset_sig = offset.unwrap_or(handle.offset);
    let max_sig = handle.max;
    let viewport_ref = use_ref();
    let content_ref = use_ref();
    handle.publish_viewport(viewport_ref.clone(), direction);
    let thumb_pos = use_signal(0.0f32);
    let thumb_size = use_signal(0.0f32);
    let thumb_travel = use_signal(0.0f32);
    let thumb_op = use_signal(0.0f32);
    let Some(scope) = current_scope() else {
        no_scope()
    };

    let fling: Rc<Cell<f32>> = memo_cell!(scope, Rc<Cell<f32>>, Rc::new(Cell::new(0.0f32)));
    let gesture: Rc<ScrollGesture> = memo_cell!(
        scope,
        Rc<ScrollGesture>,
        Rc::new(ScrollGesture {
            start: Cell::new(0.0),
            locked_out: Cell::new(false)
        })
    );
    let held: Rc<Cell<bool>> = memo_cell!(scope, Rc<Cell<bool>>, Rc::new(Cell::new(false)));
    let soft: Rc<Cell<bool>> = memo_cell!(scope, Rc<Cell<bool>>, Rc::new(Cell::new(false)));
    let hovered: Rc<Cell<bool>> = memo_cell!(scope, Rc<Cell<bool>>, Rc::new(Cell::new(false)));

    install_clamp(
        &scope,
        ClampArgs {
            direction,
            offset: offset_sig,
            max: max_sig,
            fling: &fling,
            held: &held,
            bounce,
            viewport: &viewport_ref,
            content: &content_ref,
            thumb_pos,
            thumb_size,
            thumb_travel,
            thumb_op,
            scrollbar,
            on_scroll,
            soft: &soft,
            hovered: &hovered,
            target: handle.target_cell(),
        },
    );

    let viewport_children = build_viewport(ViewportArgs {
        direction,
        offset: offset_sig,
        content_ref: &content_ref,
        children,
        sticky,
        scrollbar,
        thumb: ThumbArgs {
            offset: offset_sig,
            max: max_sig,
            fling: &fling,
            held: &held,
            thumb_fill,
            pos: &thumb_pos,
            size: &thumb_size,
            travel: &thumb_travel,
            op: &thumb_op,
            bounce,
            soft: &soft,
            hovered: &hovered,
        },
    });
    scroll_viewport_group(
        width,
        height,
        direction,
        overscroll,
        viewport_ref.clone(),
        &offset_sig,
        &max_sig,
        &fling,
        &held,
        &gesture,
        &viewport_ref,
        &thumb_pos,
        &thumb_size,
        bounce,
        &soft,
        &hovered,
        viewport_children,
    )
}
