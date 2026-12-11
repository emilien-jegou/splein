// Single responsibility: The scrollbar thumb element and its drag-to-scroll handlers.

#![allow(clippy::too_many_arguments)] // The thumb needs the whole scroll configuration to stay in sync.

use super::clamp::ScrollGesture;
use super::motion::ScrollMotion;
use super::*;
use super::imports::*;
use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Anchor, Chain, Direction, Sizing};
use riode_core::input::{DragInfo, HoverInfo, PointerEvent, Propagation};
use riode_core::reactive::prop::{IntoProp, Prop};
use riode_core::reactive::Signal;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Everything a thumb drag needs: the axis it maps, the motion it steers, and the signals it reads
/// its own geometry from.
struct ThumbDrag {
    direction: Direction,
    motion: Rc<RefCell<ScrollMotion>>,
    gesture: Rc<ScrollGesture>,
    offset: Signal<f32>,
    bounce: bool,
    hovered: Rc<Cell<bool>>,
    travel: Signal<f32>,
}

impl ThumbDrag {
    /// Whether this thumb maps the horizontal channel.
    fn horizontal(&self) -> bool {
        self.direction == Direction::Horizontal
    }

    /// Offset of the cursor along this axis, in window px.
    fn along(&self, info: &DragInfo) -> f32 {
        match self.direction {
            Direction::Vertical => info.delta.y,
            Direction::Horizontal => info.delta.x,
        }
    }

    fn start(&self, _info: &DragInfo) -> Propagation {
        let mut motion = self.motion.borrow_mut();
        self.gesture.start(self.horizontal()).set(motion.x);
        motion.held = true;
        let x = motion.x;
        motion.place(x);
        motion.held = true;
        Propagation::Stop
    }

    fn step(&self, info: &DragInfo) -> Propagation {
        let (travel, max) = (self.travel.get(), self.motion.borrow().max);
        if travel <= 0.0 || max <= 0.0 {
            return Propagation::Stop;
        }
        let raw = self.gesture.start(self.horizontal()).get() + self.along(info) / travel * max;
        let mut motion = self.motion.borrow_mut();
        motion.x = raw;
        motion.target = raw;
        let shown = if self.bounce {
            motion.shown()
        } else {
            raw.clamp(0.0, max)
        };
        self.offset.set_if_changed(shown);
        Propagation::Stop
    }

    fn end(&self, info: &DragInfo) -> Propagation {
        let travel = self.travel.get();
        let mut motion = self.motion.borrow_mut();
        motion.held = false;
        if travel > 0.0 && motion.max > 0.0 {
            let speed = self.along(info) / travel * motion.max;
            motion.v = speed.clamp(-motion.gesture_cap(), motion.gesture_cap());
        }
        if motion.v == 0.0 {
            let x = motion.x;
            motion.place(x);
        } else if self.bounce && (motion.x < 0.0 || motion.x > motion.max) {
            motion.spring_back();
        } else {
            let v = motion.v;
            motion.fling(v);
        }
        Propagation::Stop
    }
}

pub(crate) struct ThumbArgs<'a> {
    pub(super) direction: Direction,
    pub(super) motion: &'a Rc<RefCell<ScrollMotion>>,
    pub(super) gesture: &'a Rc<ScrollGesture>,
    pub(super) thumb_fill: Option<Chain>,
    pub(super) pos: &'a Signal<f32>,
    pub(super) size: &'a Signal<f32>,
    pub(super) travel: &'a Signal<f32>,
    pub(super) op: &'a Signal<f32>,
    pub(super) w: &'a Signal<f32>,
    pub(super) bounce: bool,
    pub(super) offset: Signal<f32>,
    pub(super) hovered: &'a Rc<Cell<bool>>,
}

pub(crate) fn scroll_thumb(args: ThumbArgs<'_>) -> Element {
    let ThumbArgs {
        direction,
        motion,
        gesture,
        thumb_fill,
        pos,
        size,
        travel,
        op,
        w,
        bounce,
        offset,
        hovered,
    } = args;
    let drag = Rc::new(ThumbDrag {
        direction,
        motion: Rc::clone(motion),
        gesture: Rc::clone(gesture),
        offset,
        bounce,
        hovered: Rc::clone(hovered),
        travel: *travel,
    });
    let enter = Rc::clone(&drag);
    let moved = Rc::clone(&drag);
    let down = Rc::clone(&drag);
    let stepping = Rc::clone(&drag);
    let up = Rc::clone(&drag);
    let out = Rc::clone(&drag);
    let extent = *size;
    let span = *travel;
    // One typed prop per number, then the arms only choose an order: `f32` reaches both a `Sizing`
    // and a `Prop<f32>` slot, and the two arms cannot be inferred apart as one tuple.
    // The eased thickness: 8 px at rest, 11 while the pointer is on the bar.
    let thumb: Prop<Sizing> = (*w).into_prop();
    let along: Prop<Sizing> = extent.into_prop();
    let inset: Prop<f32> = (-THUMB_INSET).into_prop();
    let along_pos: Prop<f32> = (*pos).into_prop();
    let (anchor, width, height, x, y) = match direction {
        Direction::Vertical => (
            Anchor::TopRight,
            thumb,
            along,
            inset,
            along_pos,
        ),
        Direction::Horizontal => (
            Anchor::BottomLeft,
            along,
            thumb,
            along_pos,
            inset,
        ),
    };
    let opacity = *op;
    view! {
        <g
            absolute=true
            anchor=anchor
            w=width
            h=height
            x=x
            y=y
            visible={move || span.get() > 0.0 && opacity.get() > 0.0}
            on:click={move |_| Propagation::Stop}
            on:pointer-enter={move |_: &HoverInfo| enter.hovered.set(true)}
            on:pointer-move={move |_: &PointerEvent| moved.hovered.set(true)}
            on:pointer-leave={move |_: &HoverInfo| out.hovered.set(false)}
            on:drag-start={move |info: &DragInfo| down.start(info)}
            on:drag-step={move |info: &DragInfo| stepping.step(info)}
            on:drag-end={move |info: &DragInfo| up.end(info)}
        />
    }
    .surface_opt(thumb_fill)
    .into_element()
}
