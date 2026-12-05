// Single responsibility: The thumb-metric totality test — a resize transient must not panic the thumb math.

use super::*;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::reactive::{ReactiveRuntime, Signal};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn clamp_on(runtime: &Rc<RefCell<ReactiveRuntime>>) -> ScrollClamp {
    let sig = |v: f32| Signal::new(Rc::clone(runtime), v);
    ScrollClamp {
        direction: Direction::Vertical,
        motion: Rc::new(RefCell::new(ScrollMotion::new(0.0))),
        offset: sig(0.0),
        velocity: sig(0.0),
        max: sig(0.0),
        bounce: false,
        viewport: ElementRef::new(Rc::clone(runtime)),
        content: ElementRef::new(Rc::clone(runtime)),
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
        always_visible: false,
        report: Rc::new(ScrollReport::new(None)),
        last_emitted: Cell::new(f32::NAN),
        primed: Cell::new(false),
        ticker_generation: Cell::new(None),
    }
}

/// A resize transient can hand the thumb math a viewport smaller than [`THUMB_MIN`] (a 13.2px
/// viewport was observed mid-resize). The old `.clamp(THUMB_MIN, view_extent)` PANICKED on that
/// inversion — every resize frame died, the scene froze, and the panic churn read as lag. The thumb
/// math must be total for any extent, including zero and NaN.
#[test]
fn thumb_size_is_total_on_degenerate_viewports() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let clamp = clamp_on(&runtime);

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
