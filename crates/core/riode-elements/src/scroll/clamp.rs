// Single responsibility: Post-layout scroll physics, fling decay, spring interpolation, and thumb animation.

use super::*;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::foundation::Direction;
use riode_core::reactive::{Readable, Signal, Ticker};
use std::cell::Cell;
use std::rc::{Rc, Weak};

#[derive(Clone)]
pub(crate) struct ScrollGesture {
    pub start: Cell<f32>,
    pub locked_out: Cell<bool>,
}

pub(crate) struct ScrollPump {
    pub cell: Weak<ScrollClamp>,
}

#[derive(Clone, Copy)]
struct ThumbMetrics {
    view_extent: f32,
    content_extent: f32,
    max: f32,
    current: f32,
    dt: f32,
}

impl ScrollPump {
    fn live(cell: &ScrollClamp) -> bool {
        if cell.fling.get() != 0.0 || cell.target.get().is_some() {
            return true;
        }
        let (off, max) = (cell.last_emitted.get(), cell.last_max.get());
        if off < 0.0 || off > max {
            return true;
        }
        if !(cell.thumbs && max > 0.0) {
            return false;
        }
        let op = cell.last_op.get();
        (op > 0.0 && op < THUMB_ALPHA) || cell.idle.get() < FADE_DELAY + FADE_TIME
    }
}

impl Ticker for ScrollPump {
    fn advance(&mut self, _dt: f32) -> bool {
        self.cell.upgrade().is_some()
    }

    fn is_active(&self) -> bool {
        self.cell.upgrade().is_some_and(|c| Self::live(&c))
    }
}

pub(crate) struct ScrollClamp {
    pub direction: Direction,
    pub offset: Signal<f32>,
    pub max: Signal<f32>,
    pub fling: Rc<Cell<f32>>,
    pub held: Rc<Cell<bool>>,
    pub bounce: bool,
    pub viewport: ElementRef,
    pub content: ElementRef,
    pub thumb_pos: Signal<f32>,
    pub thumb_size: Signal<f32>,
    pub thumb_travel: Signal<f32>,
    pub thumb_op: Signal<f32>,
    pub last_max: Cell<f32>,
    pub last_op: Cell<f32>,
    pub reveal: Cell<f32>,
    pub idle: Cell<f32>,
    pub hovered: Rc<Cell<bool>>,
    pub thumbs: bool,
    pub on_scroll: Option<OnScroll>,
    pub last_emitted: Cell<f32>,
    pub primed: Cell<bool>,
    pub was_beyond: Cell<bool>,
    pub soft: Rc<Cell<bool>>,
    /// Where a smooth scroll is heading, shared with the `ScrollHandle` that requested it.
    pub target: Rc<Cell<Option<f32>>>,
    /// Velocity of the smooth-scroll spring. Separate from `fling` on purpose: `fling` means
    /// "the user threw the view", and that is exactly what must cancel a smooth scroll.
    pub target_velocity: Cell<f32>,
    pub(super) ticker_generation: Cell<Option<u64>>,
}

impl ScrollClamp {
    pub(crate) fn ensure_ticker(self: &Rc<Self>, force: bool) {
        let runtime = self.offset.runtime();
        let generation = runtime.borrow().current_build_gen();
        if !force && self.ticker_generation.get() == generation {
            return;
        }
        self.offset.attach(Box::new(ScrollPump {
            cell: Rc::downgrade(self),
        }));
        self.ticker_generation.set(generation);
    }

    fn resolve_free(&self, dt: f32, max: f32) {
        let cur = self.offset.get();
        let beyond = cur < 0.0 || cur > max;
        let soft = self.soft.take();
        if beyond && !soft && !self.was_beyond.get() && self.fling.get() == 0.0 {
            self.offset.set(cur.clamp(0.0, max));
        } else if dt > 0.0 {
            if cur < 0.0 || cur > max {
                let target = cur.clamp(0.0, max);
                let mut x = cur - target;
                let mut v = self.fling.get();
                v += (-SPRING_K * x - SPRING_C * v) * dt;
                x += v * dt;
                if x.abs() < SPRING_X_EPS && v.abs() < SPRING_V_EPS {
                    self.offset.set(target);
                    self.fling.set(0.0);
                } else {
                    self.offset.set(target + x);
                    self.fling.set(v);
                }
            } else {
                let v = self.fling.get();
                if v != 0.0 {
                    self.offset.set(cur + v * dt);
                    let decayed = v * (-dt * FLING_DECAY).exp();
                    self.fling.set(if decayed.abs() < FLING_STOP {
                        0.0
                    } else {
                        decayed
                    });
                }
            }
        }
        let settled = self.offset.get();
        self.was_beyond.set(settled < 0.0 || settled > max);
    }

    /// Springs toward an explicit target, then arrives and clears it.
    ///
    /// Same constants as the overscroll spring, so a focus scroll and a bounce have the same
    /// feel. `max` is re-read every frame: a list can grow or shrink under an animation.
    fn resolve_target(&self, dt: f32, max: f32, goal: f32) {
        if dt <= 0.0 {
            return;
        }
        let goal = goal.clamp(0.0, max);
        let mut x = self.offset.get() - goal;
        let mut v = self.target_velocity.get();
        v += (-SPRING_K * x - SPRING_C * v) * dt;
        x += v * dt;
        if x.abs() < SPRING_X_EPS && v.abs() < SPRING_V_EPS {
            self.offset.set(goal);
            self.target_velocity.set(0.0);
            self.target.set(None);
        } else {
            self.offset.set((goal + x).clamp(0.0, max));
            self.target_velocity.set(v);
        }
    }

    pub(crate) fn resolve(&self, dt: f32) {
        let dt = dt.min(1.0 / 20.0);
        let (Some(view), Some(content)) = (self.viewport.rect(), self.content.rect()) else {
            return;
        };
        let prior_offset = self.offset.get();
        let prior_max = self.last_max.get();
        let (view_extent, content_extent) = match self.direction {
            Direction::Vertical => (view.height, content.height),
            Direction::Horizontal => (view.width, content.width),
        };
        let max = (content_extent - view_extent).max(0.0);
        self.max.set_if_changed(max);
        self.last_max.set(max);
        // The user wins: a grab or a throw cancels a smooth scroll before it can fight them.
        if self.held.get() || self.fling.get() != 0.0 {
            self.target.set(None);
            self.target_velocity.set(0.0);
        }
        if !self.held.get() {
            if let Some(goal) = self.target.get() {
                self.resolve_target(dt, max, goal);
            } else if self.bounce {
                self.resolve_free(dt, max);
            } else {
                let v = self.fling.get();
                if v != 0.0 && dt > 0.0 {
                    self.offset.set(self.offset.get() + v * dt);
                    let decayed = v * (-dt * FLING_DECAY).exp();
                    self.fling.set(if decayed.abs() < FLING_STOP {
                        0.0
                    } else {
                        decayed
                    });
                }
                let clamped = self.offset.get().clamp(0.0, max);
                if clamped != self.offset.get() {
                    self.offset.set(clamped);
                    self.fling.set(0.0);
                }
            }
        }
        let current = self.offset.get();
        if current != prior_offset || max != prior_max {
            riode_core::runtime::frame_trace::event(
                "scroll.resolve",
                format_args!(
                    "direction={:?} offset={prior_offset:.2}->{current:.2} max={prior_max:.2}->{max:.2} viewport={view_extent:.1} content={content_extent:.1} fling={:.2}",
                    self.direction,
                    self.fling.get(),
                ),
            );
        }
        if !self.primed.get() {
            self.primed.set(true);
            self.last_emitted.set(current);
        } else if current != self.last_emitted.get() {
            self.last_emitted.set(current);
            self.idle.set(0.0);
            if let Some(cb) = &self.on_scroll {
                (cb.0)(current);
            }
        } else {
            self.idle.set(self.idle.get() + dt);
        }
        if self.thumbs {
            self.update_thumbs(ThumbMetrics {
                view_extent,
                content_extent,
                max,
                current,
                dt,
            });
        }
    }

    fn update_thumbs(&self, metrics: ThumbMetrics) {
        let ThumbMetrics {
            view_extent,
            content_extent,
            max,
            current,
            dt,
        } = metrics;
        let lane = (view_extent - 2.0 * THUMB_EDGE).max(0.0);
        // Total by construction: `f32::clamp` PANICS on inverted bounds, and a
        // resize transient can hand this a viewport smaller than THUMB_MIN
        // (every resize frame then dies, the scene freezes, and the panic
        // churn reads as lag). The floor only bows when the track itself is
        // smaller than the minimum thumb; the lane clamp has the last word.
        let thumb_size = if max <= 0.0 {
            0.0
        } else {
            (view_extent * view_extent / content_extent)
                .max(THUMB_MIN)
                .min(view_extent.max(THUMB_MIN))
                .max(0.0)
                .min(lane)
        };
        self.thumb_size.set_if_changed(thumb_size);
        let travel = (lane - thumb_size).max(0.0);
        self.thumb_travel.set_if_changed(travel);
        let pos = if max <= 0.0 {
            0.0
        } else {
            THUMB_EDGE + current.clamp(0.0, max) / max * travel
        };
        self.thumb_pos.set_if_changed(pos);

        let target = if max <= 0.0 {
            0.0
        } else if self.hovered.get() {
            THUMB_ALPHA
        } else {
            let idle = self.idle.get();
            if idle < FADE_DELAY {
                THUMB_ALPHA
            } else if idle >= FADE_DELAY + FADE_TIME {
                0.0
            } else {
                THUMB_ALPHA * (1.0 - (idle - FADE_DELAY) / FADE_TIME)
            }
        };

        let op = if target > 0.0 && self.last_op.get() == 0.0 {
            self.reveal.set(self.reveal.get() + dt);
            (THUMB_ALPHA * self.reveal.get() / FADE_IN).min(target)
        } else {
            if target == 0.0 {
                self.reveal.set(0.0);
            }
            target
        };
        self.thumb_op.set_if_changed(op);
        self.last_op.set(op);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode_core::dsl::element_ref::ElementRef;
    use riode_core::reactive::{ReactiveRuntime, Signal};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// A resize transient can hand the thumb math a viewport smaller than
    /// [`THUMB_MIN`] (a 13.2px viewport was observed mid-resize). The old
    /// `.clamp(THUMB_MIN, view_extent)` PANICKED on that inversion — every
    /// resize frame died, the scene froze, and the panic churn read as lag.
    /// The thumb math must be total for any extent, including zero and NaN.
    #[test]
    fn thumb_size_is_total_on_degenerate_viewports() {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        let sig = |v: f32| Signal::new(Rc::clone(&runtime), v);
        let clamp = ScrollClamp {
            direction: Direction::Vertical,
            offset: sig(0.0),
            max: sig(0.0),
            target: Rc::new(Cell::new(None)),
            target_velocity: Cell::new(0.0),
            fling: Rc::new(Cell::new(0.0)),
            held: Rc::new(Cell::new(false)),
            bounce: false,
            viewport: ElementRef::new(Rc::clone(&runtime)),
            content: ElementRef::new(Rc::clone(&runtime)),
            thumb_pos: sig(0.0),
            thumb_size: sig(0.0),
            thumb_travel: sig(0.0),
            thumb_op: sig(0.0),
            last_max: Cell::new(0.0),
            last_op: Cell::new(0.0),
            reveal: Cell::new(0.0),
            idle: Cell::new(f32::INFINITY),
            hovered: Rc::new(Cell::new(false)),
            thumbs: true,
            on_scroll: None,
            last_emitted: Cell::new(f32::NAN),
            primed: Cell::new(false),
            was_beyond: Cell::new(false),
            soft: Rc::new(Cell::new(false)),
            ticker_generation: Cell::new(None),
        };

        for (view_extent, content_extent) in [
            (13.2, 1_000_000.0), // the observed resize transient (< THUMB_MIN)
            (0.0, 100.0),        // unmeasured viewport
            (110.0, 1152.0),     // the demo's healthy case (thumb = 24)
            (f32::NAN, 100.0),   // poisoned metric: degrade to 0, never panic
        ] {
            clamp.update_thumbs(ThumbMetrics {
                view_extent,
                content_extent,
                max: (content_extent - view_extent).max(0.0),
                current: 0.0,
                dt: 0.0,
            });
            let size = clamp.thumb_size.get();
            assert!(
                size.is_finite() && size >= 0.0,
                "thumb size not total at view={view_extent}: {size}"
            );
            if view_extent.is_finite() && view_extent > 0.0 {
                assert!(
                    size <= view_extent,
                    "thumb larger than its viewport at view={view_extent}: {size}"
                );
            }
            // The healthy case still floors at THUMB_MIN.
            if view_extent == 110.0 {
                assert!(
                    (size - 24.0).abs() < 0.01,
                    "healthy-case thumb lost its floor: {size}"
                );
            }
        }
    }
}
