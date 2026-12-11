// Responsibility: Assembly of the scroll viewport group — one group carrying the interaction closures onto the content.

#![allow(clippy::too_many_arguments)] // Scroll helper receives the complete interaction configuration.

use super::axes::ScrollAxes;
use super::axis::ScrollAxis;
use super::bindings::ScrollBindings;
use super::channel::ScrollAxisChannel;
use super::clamp::ScrollGesture;
use super::*;
use crate::group::{group, GroupElement};
use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::foundation::Size;
use riode_core::input::{
    ClickInfo, DragInfo, KeyEvent, WheelInfo,
};
use riode_core::reactive::Signal;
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
    key_view_ref: &ElementRef,
    thumb_pos: Signal<f32>,
    thumb_size: Signal<f32>,
    bounce: bool,
    content_ref: &ElementRef,
    snap: ScrollSnap,
    snap_offset: f32,
    children: Vec<Element>,
    scrollbar: ScrollerStyle,
    keybinds: bool,
) -> GroupElement {
    let axis = ScrollAxis::from(axes);
    let bindings = Rc::new(ScrollBindings {
        axes,
        x: x.clone(),
        y: y.clone(),
        bounce,
        gesture: Rc::clone(gesture),
        key_view: key_view_ref.clone(),
        content: content_ref.clone(),
        snap,
        snap_offset,
        thumb_pos,
        thumb_size,
        track: scrollbar.shown(),
    });
    let drag_start = Rc::clone(&bindings);
    let drag_step = Rc::clone(&bindings);
    let drag_end = Rc::clone(&bindings);
    let wheel = Rc::clone(&bindings);
    let key = Rc::clone(&bindings);
    let click = Rc::clone(&bindings);
    // Built with the builder rather than written as `view! { <scroll …> }`: the tag *is* this
    // component now, so a tag here would be the body calling itself.
    let mut viewport = group()
        .scroll(axis)
        .w(width)
        .h(height)
        .overscroll(overscroll)
        .bind_ref(viewport_ref)
        .on_drag_start(move |info: &DragInfo| drag_start.drag_start(info))
        .on_drag_step(move |info: &DragInfo| drag_step.drag_step(info))
        .on_drag_end(move |info: &DragInfo| drag_end.drag_end(info))
        .on_wheel(move |info: &WheelInfo| wheel.wheel(info))
        .on_click(move |info: &ClickInfo| click.click(info));
    for child in children {
        viewport = viewport.child(child);
    }
    // The keyboard is *registered*, not guarded: a viewport that declines it has no handler for the
    // walk to reach, so an enclosing view or the app's own binding gets the key with no arm running
    // at all. `no-keybinds` is the one opt-out that has to be structural rather than a check.
    let viewport = if keybinds {
        viewport.on_key(move |info: &KeyEvent| key.key(info))
    } else {
        viewport
    };
    // The caller wraps the node: the area rides the viewport box itself, so everything it contains
    // resolves it, nothing outside does, and no wrapper re-parents the absolutely positioned content
    // group.
    viewport
}

#[cfg(test)]
#[path = "gesture_tests.rs"]
mod gesture_tests;
