// Responsibility: Drag gesture pointer tracking, grab offset calculation, and velocity release handoff.

use crate::group::handlers::Behavior;
use crate::group::GroupElement;
use riode_core::foundation::geometry::Point;
use riode_core::input::{DragInfo, PointerEvent};
use riode_core::reactive::{use_signal, Signal};
use std::rc::Rc;

type PointerCallback = Rc<dyn Fn(&PointerEvent)>;
type DragCallback = Rc<dyn Fn(&DragInfo)>;
pub fn use_gesture() -> Signal<Option<Point>> {
    use_signal(None)
}

pub struct Drag {
    at: Signal<Option<Point>>,
    held: Signal<bool>,
    grab: Signal<Point>,
    on_grab: Option<PointerCallback>,
    on_step: Option<DragCallback>,
    on_end: Option<DragCallback>,
}

impl Drag {
    pub fn start(at: Signal<Option<Point>>) -> Self {
        Self {
            at,
            held: use_signal(false),
            grab: use_signal(Point::ZERO),
            on_grab: None,
            on_step: None,
            on_end: None,
        }
    }

    /// The pointer-down callback, named apart from the grab *position* accessor.
    pub fn grab(mut self, f: impl Fn(&PointerEvent) + 'static) -> Self {
        self.on_grab = Some(Rc::new(f));
        self
    }

    /// Whether a drag is in flight. Written by the gesture handlers; readable, because
    /// a drag helper that keeps the answer to itself makes the caller re-derive it.
    pub fn held(&self) -> Signal<bool> {
        self.held
    }

    /// Where the pointer went down for the current drag, in window coordinates.
    pub fn grab_at(&self) -> Signal<Point> {
        self.grab
    }

    pub fn step(mut self, f: impl Fn(&DragInfo) + 'static) -> Self {
        self.on_step = Some(Rc::new(f));
        self
    }

    pub fn end(mut self, f: impl Fn(&DragInfo) + 'static) -> Self {
        self.on_end = Some(Rc::new(f));
        self
    }
}

impl Behavior for Drag {
    /// Attaches the grab to the row's own `pointer-down`.
    ///
    /// A press belongs to whatever it landed on: a control inside the row — a checkbox, a slider,
    /// the scrollbar thumb — answers [`Propagation::Stop`](riode_core::input::Propagation) and the
    /// row's handler never runs, so the grab cannot start on it. Nothing here has to know which
    /// descendants are interactive; declaring it is the control's job.
    fn attach(self, row: GroupElement) -> GroupElement {
        let Self {
            at,
            held,
            grab,
            on_grab,
            on_step,
            on_end,
        } = self;
        let grab_cb = on_grab;
        let step_cb = on_step;
        let end_cb = on_end;
        let step_start = step_cb.clone();

        row.on_pointer_down(move |e: &PointerEvent| {
            grab.set(e.position);
            held.set(true);
            if let Some(g) = grab_cb.as_ref() {
                g(e);
            }
        })
        .on_drag_start(move |info: &DragInfo| {
            at.set(Some(info.position));
            if let Some(s) = step_start.as_ref() {
                s(info);
            }
        })
        .on_drag_step({
            let step_cb = step_cb.clone();
            move |info: &DragInfo| {
                at.set(Some(info.position));
                if let Some(s) = step_cb.as_ref() {
                    s(info);
                }
            }
        })
        .on_drag_end(move |info: &DragInfo| {
            if let Some(e) = end_cb.as_ref() {
                e(info);
            }
            at.set(None);
            held.set(false);
        })
    }
}
