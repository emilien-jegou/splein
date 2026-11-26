// Single responsibility: Interaction handlers and scrollbar thumb rendering for scroll viewports.

#![allow(clippy::too_many_arguments)] // Scroll helper receives the complete interaction configuration.

use super::clamp::ScrollGesture;
use super::*;
use crate::g;
use crate::view;
use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Anchor, Direction, Material, Size};
use riode_core::input::{
    ClickInfo, DragInfo, HoverInfo, KeyCode, KeyEvent, PointerEvent, Propagation, WheelInfo,
};
use riode_core::reactive::prop::IntoProp;
use riode_core::reactive::Signal;
use std::cell::Cell;
use std::rc::Rc;

struct ScrollBindings {
    direction: Direction,
    bounce: bool,
    offset: Signal<f32>,
    max: Signal<f32>,
    fling: Rc<Cell<f32>>,
    held: Rc<Cell<bool>>,
    gesture: Rc<ScrollGesture>,
    soft: Rc<Cell<bool>>,
    hovered: Rc<Cell<bool>>,
    key_view: ElementRef,
    thumb_pos: Signal<f32>,
    thumb_size: Signal<f32>,
}

impl ScrollBindings {
    fn drag_start(&self, _info: &DragInfo) -> Propagation {
        self.gesture.start.set(self.offset.get());
        self.gesture.locked_out.set(false);
        self.fling.set(0.0);
        self.held.set(true);
        Propagation::Stop
    }

    fn drag_step(&self, info: &DragInfo) -> Propagation {
        if self.gesture.locked_out.get() {
            return Propagation::Stop;
        }
        let total = info.delta;
        let (main_delta, cross_delta) = match self.direction {
            Direction::Vertical => (total.y, total.x),
            Direction::Horizontal => (total.x, total.y),
        };
        if cross_delta.abs() > main_delta.abs() {
            self.gesture.locked_out.set(true);
            return Propagation::Stop;
        }
        let max = self.max.get();
        let raw = self.gesture.start.get() - main_delta;
        self.offset.set(if self.bounce {
            rubber_band(raw, 0.0, max)
        } else {
            raw.clamp(0.0, max)
        });
        Propagation::Stop
    }

    fn drag_end(&self, info: &DragInfo) -> Propagation {
        let locked_out = self.gesture.locked_out.get();
        self.gesture.locked_out.set(false);
        self.held.set(false);
        if !locked_out {
            let velocity = match self.direction {
                Direction::Vertical => -info.velocity.y,
                Direction::Horizontal => -info.velocity.x,
            };
            self.fling.set(velocity.clamp(-FLING_MAX, FLING_MAX));
        }
        Propagation::Stop
    }

    fn wheel(&self, wheel: &WheelInfo) -> Propagation {
        self.fling.set(0.0);
        let max = self.max.get();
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
        let raw = self.offset.get() - delta;
        self.soft.set(true);
        self.offset.set(if self.bounce {
            rubber_band(raw, 0.0, max)
        } else {
            raw.clamp(0.0, max)
        });
        Propagation::Stop
    }

    fn key(&self, key: &KeyEvent) -> Propagation {
        self.fling.set(0.0);
        let max = self.max.get().max(0.0);
        let current = self.offset.get();
        let page = match self.direction {
            Direction::Vertical => {
                (self.key_view.rect().map(|r| r.height).unwrap_or(600.0) - 48.0).max(64.0)
            }
            Direction::Horizontal => {
                (self.key_view.rect().map(|r| r.width).unwrap_or(800.0) - 48.0).max(64.0)
            }
        };
        let next = match (self.direction, &key.code) {
            (Direction::Vertical, KeyCode::Up) => current - SCROLL_LINE,
            (Direction::Vertical, KeyCode::Down) => current + SCROLL_LINE,
            (Direction::Horizontal, KeyCode::Left) => current - SCROLL_LINE,
            (Direction::Horizontal, KeyCode::Right) => current + SCROLL_LINE,
            (_, KeyCode::PageUp) => current - page,
            (_, KeyCode::PageDown) => current + page,
            (_, KeyCode::Home) => 0.0,
            (_, KeyCode::End) => max,
            (_, KeyCode::Char(' ')) => {
                if key.shift {
                    current - page
                } else {
                    current + page
                }
            }
            (_, KeyCode::Text(_))
            | (_, KeyCode::Enter)
            | (_, KeyCode::Backspace)
            | (_, KeyCode::Delete)
            | (_, KeyCode::Tab) => return Propagation::Bubble,
            _ => return Propagation::Bubble,
        };
        self.offset.set(next.clamp(0.0, max));
        Propagation::Stop
    }

    fn click(&self, info: &ClickInfo) {
        self.fling.set(0.0);
        let max = self.max.get();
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
        let page = (size - 48.0).max(64.0);
        let center = self.thumb_size.get() * 0.5;
        let next = if pos < center {
            self.offset.get() - page
        } else {
            self.offset.get() + page
        };
        self.offset.set(next.clamp(0.0, max));
    }
}

pub(crate) fn scroll_viewport_group(
    width: Size,
    height: Size,
    direction: Direction,
    overscroll: f32,
    viewport_ref: ElementRef,
    offset_sig: &Signal<f32>,
    max_sig: &Signal<f32>,
    fling: &Rc<Cell<f32>>,
    held: &Rc<Cell<bool>>,
    gesture: &Rc<ScrollGesture>,
    key_view_ref: &ElementRef,
    thumb_pos_sig: &Signal<f32>,
    thumb_size_sig: &Signal<f32>,
    bounce: bool,
    soft: &Rc<Cell<bool>>,
    hovered: &Rc<Cell<bool>>,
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
        offset: *offset_sig,
        max: *max_sig,
        fling: Rc::clone(fling),
        held: Rc::clone(held),
        gesture: Rc::clone(gesture),
        soft: Rc::clone(soft),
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

pub(crate) fn scroll_thumb(
    direction: Direction,
    offset_sig: &Signal<f32>,
    max_sig: &Signal<f32>,
    fling: &Rc<Cell<f32>>,
    held: &Rc<Cell<bool>>,
    thumb_fill: Option<Material>,
    thumb_pos: &Signal<f32>,
    thumb_size: &Signal<f32>,
    thumb_travel: &Signal<f32>,
    thumb_op: &Signal<f32>,
    bounce: bool,
    soft: &Rc<Cell<bool>>,
    hovered: &Rc<Cell<bool>>,
) -> Element {
    let fling = Rc::clone(fling);
    let offset = *offset_sig;
    let grab = Rc::new(Cell::new(0.0f32));
    let grab_step = Rc::clone(&grab);
    let offset_step = *offset_sig;
    let max_step = *max_sig;
    let soft_step = Rc::clone(soft);
    let travel_step = *thumb_travel;
    let thumb_size_step = *thumb_size;
    let fling_end = Rc::clone(&fling);
    let held_start = Rc::clone(held);
    let held_end = Rc::clone(held);
    let max_end = *max_sig;
    let travel_end = *thumb_travel;
    let max_visible = *max_sig;
    let op_visible = *thumb_op;
    let hover_thumb_enter = Rc::clone(hovered);
    let hover_thumb_move = Rc::clone(hovered);

    let (anchor, width, height, x, y) = match direction {
        Direction::Vertical => (
            Anchor::TopRight,
            THUMB_WIDTH.into_prop(),
            (*thumb_size).into_prop(),
            (-THUMB_INSET).into_prop(),
            (*thumb_pos).into_prop(),
        ),
        Direction::Horizontal => (
            Anchor::BottomLeft,
            (*thumb_size).into_prop(),
            THUMB_WIDTH.into_prop(),
            (*thumb_pos).into_prop(),
            (-THUMB_INSET).into_prop(),
        ),
    };
    view! {
        <g
            absolute=true
            anchor={anchor}
            w={width}
            h={height}
            x={x}
            y={y}
            surface_opt={thumb_fill}
            visible={move || max_visible.get() > 0.0 && op_visible.get() > 0.0}
            on_click_handled={move |_| Propagation::Stop}
            on_pointer_enter={move |_: &HoverInfo| hover_thumb_enter.set(true)}
            on_pointer_move={move |_: &PointerEvent| hover_thumb_move.set(true)}
            on_drag_start_handled={move |_info: &DragInfo| {
            grab.set(offset.get());
            fling.set(0.0);
            held_start.set(true);
            Propagation::Stop
        }}
            on_drag_step_handled={move |info: &DragInfo| {
            let (travel, max) = (travel_step.get(), max_step.get());
            if travel > 0.0 && max > 0.0 {
                let delta = match direction {
                    Direction::Vertical => info.delta.y,
                    Direction::Horizontal => info.delta.x,
                };
                let raw = grab_step.get() + delta / travel * max;
                let view_extent = travel + thumb_size_step.get();
                let (lo, hi) = (-0.5 * view_extent, max + 0.5 * view_extent);
                soft_step.set(true);
                offset_step.set(if bounce {
                    rubber_band(raw, 0.0, max).clamp(lo, hi)
                } else {
                    raw.clamp(0.0, max)
                });
            }
            Propagation::Stop
        }}
            on_drag_end_handled={move |info: &DragInfo| {
            held_end.set(false);
            let (travel, max) = (travel_end.get(), max_end.get());
            if travel > 0.0 && max > 0.0 {
                let vel = match direction {
                    Direction::Vertical => info.velocity.y,
                    Direction::Horizontal => info.velocity.x,
                };
                fling_end.set((vel / travel * max).clamp(-FLING_MAX, FLING_MAX));
            }
            Propagation::Stop
        }}
        />
    }
    .into_element()
}
