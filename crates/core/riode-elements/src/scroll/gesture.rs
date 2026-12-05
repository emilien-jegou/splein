// Responsibility: Assembly of the scroll viewport group — one group carrying the interaction closures onto the content.

#![allow(clippy::too_many_arguments)] // Scroll helper receives the complete interaction configuration.

use super::axes::ScrollAxes;
use super::axis::ScrollAxis;
use super::bindings::ScrollBindings;
use super::channel::ScrollAxisChannel;
use super::clamp::ScrollGesture;
use super::*;
use crate::view;
use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::IntoElement;
use riode_core::foundation::Size;
use riode_core::input::{
    ClickInfo, DragInfo, HoverInfo, KeyEvent, PointerEvent, WheelInfo,
};
use riode_core::reactive::context::Provided;
use riode_core::reactive::Signal;
use std::cell::Cell;
use std::rc::Rc;

pub(crate) fn scroll_viewport_group(
    width: Size,
    height: Size,
    axes: ScrollAxes,
    overscroll: f32,
    viewport_ref: ElementRef,
    x: &ScrollAxisChannel,
    y: &ScrollAxisChannel,
    gesture: &Rc<ScrollGesture>,
    hovered: &Rc<Cell<bool>>,
    key_view_ref: &ElementRef,
    thumb_pos: Signal<f32>,
    thumb_size: Signal<f32>,
    bounce: bool,
    content_ref: &ElementRef,
    snap: ScrollSnap,
    snap_offset: f32,
    children: Vec<Element>,
    grant: Option<Provided>,
    scrollbar: Scrollbar,
) -> Element {
    let axis = ScrollAxis::from(axes);
    let bindings = Rc::new(ScrollBindings {
        axes,
        x: x.clone(),
        y: y.clone(),
        bounce,
        gesture: Rc::clone(gesture),
        hovered: Rc::clone(hovered),
        key_view: key_view_ref.clone(),
        content: content_ref.clone(),
        snap,
        snap_offset,
        thumb_pos,
        thumb_size,
        track: scrollbar != Scrollbar::Hidden,
    });
    let hover_enter = Rc::clone(&bindings);
    let hover_move = Rc::clone(&bindings);
    let leave = Rc::clone(&bindings);
    let drag_start = Rc::clone(&bindings);
    let drag_step = Rc::clone(&bindings);
    let drag_end = Rc::clone(&bindings);
    let wheel = Rc::clone(&bindings);
    let key = Rc::clone(&bindings);
    let click = Rc::clone(&bindings);
    let viewport = view! {
        <scroll
            axis={axis}
            w={width}
            h={height}
            overscroll={overscroll}
            bind_ref={viewport_ref}
            on_pointer_enter={move |_: &HoverInfo| hover_enter.hovered.set(true)}
            on_pointer_move={move |_: &PointerEvent| hover_move.hovered.set(true)}
            on_pointer_leave={move |_: &HoverInfo| leave.hovered.set(false)}
            on_drag_start_handled={move |info: &DragInfo| drag_start.drag_start(info)}
            on_drag_step_handled={move |info: &DragInfo| drag_step.drag_step(info)}
            on_drag_end_handled={move |info: &DragInfo| drag_end.drag_end(info)}
            on_wheel_handled={move |info: &WheelInfo| wheel.wheel(info)}
            on_key_handled={move |info: &KeyEvent| key.key(info)}
            on_click={move |info: &ClickInfo| click.click(info)}
        >
            {children}
        </scroll>
    };
    // The area rides the viewport box itself: everything it contains resolves it, nothing outside
    // does, and no wrapper node re-parents the absolutely positioned content group.
    match grant {
        Some(grant) => viewport.provider(grant).into_element(),
        None => viewport.into_element(),
    }
}
