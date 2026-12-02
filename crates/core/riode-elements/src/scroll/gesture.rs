// Single responsibility: Assembly of the scroll viewport group - one group carrying the interaction closures onto the content.

#![allow(clippy::too_many_arguments)] // Scroll helper receives the complete interaction configuration.

use super::clamp::ScrollGesture;
use super::bindings::ScrollBindings;
use super::*;
use crate::view;
use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Direction, Size};
use riode_core::input::{
    ClickInfo, DragInfo, HoverInfo, KeyEvent, PointerEvent, WheelInfo,
};
use riode_core::reactive::Signal;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub(crate) fn scroll_viewport_group(
    width: Size,
    height: Size,
    direction: Direction,
    overscroll: f32,
    viewport_ref: ElementRef,
    motion: &Rc<RefCell<ScrollMotion>>,
    gesture: &Rc<ScrollGesture>,
    offset_sig: &Signal<f32>,
    hovered: &Rc<Cell<bool>>,
    key_view_ref: &ElementRef,
    thumb_pos_sig: &Signal<f32>,
    thumb_size_sig: &Signal<f32>,
    bounce: bool,
    content_ref: &ElementRef,
    snap: ScrollSnap,
    snap_offset: f32,
    children: Vec<Element>,
) -> Element {
    let vertical = if direction == Direction::Vertical {
        "vertical"
    } else {
        "horizontal"
    };
    let bindings = Rc::new(ScrollBindings {
        direction,
        bounce,
        motion: Rc::clone(motion),
        gesture: Rc::clone(gesture),
        offset: *offset_sig,
        hovered: Rc::clone(hovered),
        key_view: key_view_ref.clone(),
        thumb_pos: *thumb_pos_sig,
        thumb_size: *thumb_size_sig,
        content: content_ref.clone(),
        snap,
        snap_offset,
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
    view! {
        <g
            @vertical={vertical}
            if @vertical == "vertical" { col }
            if @vertical == "horizontal" { row }
            w={width}
            h={height}
            clip=true
            scrollable=true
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
        </g>
    }
    .into_element()
}
