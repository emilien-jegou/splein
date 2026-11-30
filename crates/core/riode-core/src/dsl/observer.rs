// Responsibility: The `use_observer` hook — one routing layer over global input.
//
// GSAP's Observer as a riode hook: one detector across wheel and pointer, with
// a tolerance. The hook is routing, not capability — velocity already exists
// (the pointer tracker computes it, `set_with_velocity` carries it); what was
// missing was an application-level channel for events that belong to no node.
//
// The observer is registered on the runtime the engine's input pump notifies
// after per-node routing, and it unregisters when the handle (or the owning
// scope) drops.

use crate::input::event::{
    GlobalObserver, ObsEvent, PointerPhase, WHEEL_KIND, POINTER_KIND, WheelInfo,
};
use crate::reactive::hooks::{current_scope, next_slot, no_scope, recall_value, remember_value};
use crate::reactive::runtime::ReactiveRuntime;
use std::cell::RefCell;
use std::rc::Rc;

/// The fluent configuration `use_observer` hands its closure.
#[derive(Default)]
pub struct ObserverBuilder {
    on_down: Option<Rc<dyn Fn()>>,
    on_up: Option<Rc<dyn Fn()>>,
    on_move: Option<Rc<dyn Fn()>>,
    on_drag: Option<Rc<dyn Fn()>>,
    on_wheel: Option<Rc<dyn Fn(&WheelInfo)>>,
    tolerance: f32,
}

impl ObserverBuilder {
    /// Fires on every pointer press, wherever it lands.
    pub fn on_down(mut self, action: impl Fn() + 'static) -> Self {
        self.on_down = Some(Rc::new(action));
        self
    }

    /// Fires on every pointer release.
    pub fn on_up(mut self, action: impl Fn() + 'static) -> Self {
        self.on_up = Some(Rc::new(action));
        self
    }

    /// Fires on every button-free move.
    pub fn on_move(mut self, action: impl Fn() + 'static) -> Self {
        self.on_move = Some(Rc::new(action));
        self
    }

    /// Fires on every held-button move.
    pub fn on_drag(mut self, action: impl Fn() + 'static) -> Self {
        self.on_drag = Some(Rc::new(action));
        self
    }

    /// Fires on every wheel tick.
    pub fn on_wheel(mut self, action: impl Fn(&WheelInfo) + 'static) -> Self {
        self.on_wheel = Some(Rc::new(action));
        self
    }

    /// Ignores wheel ticks with |delta| below this (logical px).
    pub fn tolerance(mut self, tolerance: f32) -> Self {
        self.tolerance = tolerance;
        self
    }
}

/// Keeps the observer registered. Dropping it unregisters; the hook files it
/// in the scope so a rebuild recalls the same handle rather than stacking a
/// second observer (the same contract `use_effect`'s teardown gives timers).
#[derive(Clone)]
pub struct ObserverHandle {
    runtime: Rc<RefCell<ReactiveRuntime>>,
    /// Identity inside the runtime's observer list; `None` once unregistered.
    live: Rc<RefCell<Option<usize>>>,
}

impl ObserverHandle {
    /// Stops the observer.
    pub fn stop(&self) {
        if let Some(index) = self.live.borrow_mut().take() {
            self.runtime.borrow_mut().global_observers.remove(index);
        }
    }
}

impl Drop for ObserverHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// One detector across wheel and pointer, at application level:
///
/// ```ignore
/// let obs = use_observer(|o| o
///     .on_down(|| page.next())
///     .on_up(|| page.prev())
///     .tolerance(10.0));
/// ```
pub fn use_observer(config: impl FnOnce(ObserverBuilder) -> ObserverBuilder) -> ObserverHandle {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);
    if scope.is_stable() {
        if let Some(handle) = recall_value::<ObserverHandle>(&scope, slot) {
            return handle;
        }
    }
    let built = config(ObserverBuilder::default());
    let runtime = scope.runtime();
    let action = Rc::new(move |event: &ObsEvent| {
        match event {
            ObsEvent::Pointer(e) => match e.phase {
                PointerPhase::Down => built.on_down.as_ref().map(|f| f()),
                PointerPhase::Up => built.on_up.as_ref().map(|f| f()),
                PointerPhase::Move => built.on_move.as_ref().map(|f| f()),
                PointerPhase::Drag => built.on_drag.as_ref().map(|f| f()),
            },
            ObsEvent::Wheel(info) => {
                if info.delta_y.abs() < built.tolerance {
                    None
                } else {
                    built.on_wheel.as_ref().map(|f| f(info))
                }
            }
        };
    });
    let observer = GlobalObserver {
        kinds: POINTER_KIND | WHEEL_KIND,
        tolerance: built.tolerance,
        action,
    };
    let mut rt = runtime.borrow_mut();
    rt.global_observers.push(observer);
    let index = rt.global_observers.len() - 1;
    drop(rt);
    let handle = ObserverHandle {
        runtime,
        live: Rc::new(RefCell::new(Some(index))),
    };
    if scope.is_stable() {
        remember_value(&scope, slot, &handle);
    }
    handle
}
