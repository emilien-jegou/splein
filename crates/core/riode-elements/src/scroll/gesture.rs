// Single responsibility: Interaction handlers and scrollbar thumb rendering for scroll viewports.

#![allow(clippy::too_many_arguments)] // Scroll helper receives the complete interaction configuration.

use super::clamp::ScrollGesture;
use super::motion::{ScrollMotion, LAMBDA_KEYS, LAMBDA_WHEEL};
use super::*;
use crate::g;
use crate::view;
use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Direction, Size};
use riode_core::input::{
    ClickInfo, DragInfo, HoverInfo, KeyCode, KeyEvent, PointerEvent, Propagation, WheelInfo,
};
use riode_core::reactive::Signal;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// How far ahead of the offset a wheel or a key may buffer its aim, as a fraction of the viewport.
///
/// A trackpad can deliver a burst of notches in one frame; without a bound, a flick queues a move
/// several seconds long and the view keeps travelling after the hand has stopped.
const AIM_SPAN: f32 = 1.5;

/// A page key moves this fraction of the viewport, so one line of the previous page stays visible.
const PAGE_FRACTION: f32 = 0.9;

struct ScrollBindings {
    direction: Direction,
    bounce: bool,
    motion: Rc<RefCell<ScrollMotion>>,
    gesture: Rc<ScrollGesture>,
    offset: Signal<f32>,
    hovered: Rc<Cell<bool>>,
    key_view: ElementRef,
    thumb_pos: Signal<f32>,
    thumb_size: Signal<f32>,
}

impl ScrollBindings {
    /// The banded offset for the motion's current `x`, published to the caller's signal.
    fn publish(&self, motion: &ScrollMotion) {
        let shown = if self.bounce {
            motion.shown()
        } else {
            motion.x.clamp(0.0, motion.max.max(0.0))
        };
        self.offset.set_if_changed(shown);
    }

    /// The viewport extent along this axis, for the caps that are a fraction of it.
    fn extent(&self) -> f32 {
        let rect = self.key_view.rect();
        match self.direction {
            Direction::Vertical => rect.map(|r| r.height).unwrap_or(600.0),
            Direction::Horizontal => rect.map(|r| r.width).unwrap_or(800.0),
        }
        .max(1.0)
    }

    fn drag_start(&self, _info: &DragInfo) -> Propagation {
        let mut motion = self.motion.borrow_mut();
        self.gesture.start.set(motion.x);
        self.gesture.locked_out.set(false);
        // The finger owns the offset: no regime may move it until the release (§15.7).
        motion.held = true;
        let x = motion.x;
        motion.place(x);
        motion.held = true;
        Propagation::Stop
    }

    fn drag_step(&self, info: &DragInfo) -> Propagation {
        if self.gesture.locked_out.get() {
            return Propagation::Stop;
        }
        let (main_delta, cross_delta) = match self.direction {
            Direction::Vertical => (info.delta.y, info.delta.x),
            Direction::Horizontal => (info.delta.x, info.delta.y),
        };
        if cross_delta.abs() > main_delta.abs() {
            self.gesture.locked_out.set(true);
            return Propagation::Stop;
        }
        let raw = self.gesture.start.get() - main_delta;
        let mut motion = self.motion.borrow_mut();
        motion.x = raw;
        motion.target = raw;
        self.publish(&motion);
        Propagation::Stop
    }

    fn drag_end(&self, info: &DragInfo) -> Propagation {
        let locked_out = self.gesture.locked_out.get();
        self.gesture.locked_out.set(false);
        let velocity = match self.direction {
            Direction::Vertical => -info.velocity.y,
            Direction::Horizontal => -info.velocity.x,
        };
        let mut motion = self.motion.borrow_mut();
        motion.held = false;
        motion.v = velocity.clamp(-motion.gesture_cap(), motion.gesture_cap());
        if locked_out || motion.v == 0.0 {
            // A click, not a flick: land where the drag left the offset, no momentum (§15.6).
            let x = motion.x;
            motion.place(x);
        } else if self.bounce && (motion.x < 0.0 || motion.x > motion.max) {
            motion.spring_back();
        } else {
            let v = motion.v;
            motion.fling(v);
        }
        self.publish(&motion);
        Propagation::Stop
    }

    fn wheel(&self, wheel: &WheelInfo) -> Propagation {
        let max = self.motion.borrow().max;
        if max <= 0.0 {
            return Propagation::Stop;
        }
        let delta = match self.direction {
            Direction::Vertical => wheel.delta_y,
            Direction::Horizontal => {
                if wheel.delta_x != 0.0 {
                    wheel.delta_x
                } else {
                    wheel.delta_y
                }
            }
        };
        if !delta.is_finite() || delta == 0.0 {
            return Propagation::Stop;
        }
        let span = AIM_SPAN * self.extent();
        self.motion
            .borrow_mut()
            .nudge(-delta, LAMBDA_WHEEL, span);
        Propagation::Stop
    }

    fn key(&self, key: &KeyEvent) -> Propagation {
        let max = self.motion.borrow().max;
        let page = PAGE_FRACTION * self.extent();
        let (dx, absolute) = match (self.direction, &key.code) {
            (Direction::Vertical, KeyCode::Up) => (-SCROLL_LINE, false),
            (Direction::Vertical, KeyCode::Down) => (SCROLL_LINE, false),
            (Direction::Horizontal, KeyCode::Left) => (-SCROLL_LINE, false),
            (Direction::Horizontal, KeyCode::Right) => (SCROLL_LINE, false),
            (_, KeyCode::PageUp) => (-page, false),
            (_, KeyCode::PageDown) => (page, false),
            (_, KeyCode::Char(' ')) => (if key.shift { -page } else { page }, false),
            (_, KeyCode::Home) => (0.0, true),
            (_, KeyCode::End) => (max, true),
            _ => return Propagation::Bubble,
        };
        if max <= 0.0 {
            return Propagation::Stop;
        }
        let mut motion = self.motion.borrow_mut();
        if absolute {
            motion.aim(dx, LAMBDA_KEYS);
        } else {
            let span = AIM_SPAN * self.extent();
            motion.nudge(dx, LAMBDA_KEYS, span);
        }
        Propagation::Stop
    }

    /// A click in the thumb track pages toward the pointer, which is the browser's behaviour and the
    /// only gesture the track has.
    fn click(&self, info: &ClickInfo) {
        let max = self.motion.borrow().max;
        if max <= 0.0 {
            return;
        }
        let Some(v) = self.key_view.rect() else {
            return;
        };
        let (edge, size, pos) = match self.direction {
            Direction::Vertical => (
                info.position.x >= v.x + v.width - TRACK_ZONE,
                v.height,
                info.position.y - (v.y + self.thumb_pos.get()),
            ),
            Direction::Horizontal => (
                info.position.y >= v.y + v.height - TRACK_ZONE,
                v.width,
                info.position.x - (v.x + self.thumb_pos.get()),
            ),
        };
        if !edge {
            return;
        }
        let page = PAGE_FRACTION * size.max(1.0);
        let step = if pos < self.thumb_size.get() * 0.5 {
            -page
        } else {
            page
        };
        let span = AIM_SPAN * self.extent();
        self.motion.borrow_mut().nudge(step, LAMBDA_KEYS, span);
    }
}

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
