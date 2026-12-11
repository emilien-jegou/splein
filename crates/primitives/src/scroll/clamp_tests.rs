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
        thumb_w: sig(THUMB_WIDTH),
        last_max: Cell::new(0.0),
        last_thumb_w: Cell::new(THUMB_WIDTH),
        last_op: Cell::new(0.0),
        reveal: Cell::new(0.0),
        idle: Cell::new(f32::INFINITY),
        bar_hovered: Rc::new(Cell::new(false)),
        style: ScrollerStyle::Overlay,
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

/// The overlay's three pointer states, which is the whole of "who holds the bar open".
///
/// A pointer over the *content* is not a reason to keep a scrollbar lit — that is what makes an
/// overlay read as a permanent bar. Only the bar itself does: it holds the opacity and thickens the
/// thumb, and the thickening eases rather than jumps.
#[test]
fn the_bar_fades_over_content_and_holds_and_thickens_over_the_bar() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let clamp = clamp_on(&runtime);
    let frame = || ThumbMetrics {
        view_extent: 400.0,
        content_extent: 4_000.0,
        max: 3_600.0,
        current: 0.0,
        dt: 1.0 / 60.0,
    };
    // A real pump starts from "the scroll just moved" (`idle` is only bumped by `resolve`); the
    // harness starts at infinity, which is a viewport that has never scrolled.
    clamp.idle.set(0.0);
    clamp.update_thumbs(frame());
    assert!(clamp.thumb_op.get() > 0.0, "the bar never appeared");
    assert_eq!(clamp.thumb_w.get(), THUMB_WIDTH, "it appeared thick");

    // Idle past the fade, pointer on the content and off the bar: nothing keeps it.
    clamp.idle.set(FADE_DELAY + FADE_TIME + 1.0);
    clamp.update_thumbs(frame());
    assert_eq!(clamp.thumb_op.get(), 0.0, "a faded bar stayed lit");

    // Pointer on the bar: it comes back and thickens, and the thickness is eased, not switched.
    clamp.bar_hovered.set(true);
    clamp.update_thumbs(frame());
    let eased = clamp.thumb_w.get();
    assert!(
        eased > THUMB_WIDTH && eased < THUMB_WIDTH_HOVER,
        "the pointer grew the bar by {eased} px in one frame"
    );
    assert!(clamp.thumb_op.get() > 0.0, "a hovered bar stayed faded");
    // The pump has to stay awake while it eases, or the growth stops mid-way. `last_max` is what
    // `resolve` stamps each frame; the harness has to say it once, the way a real frame would.
    clamp.last_max.set(3_600.0);
    assert!(ScrollPump::live(&clamp), "the pump slept mid-thickening");
    for _ in 0..60 {
        clamp.update_thumbs(frame());
    }
    assert!((clamp.thumb_w.get() - THUMB_WIDTH_HOVER).abs() < 0.01);
    assert_eq!(
        clamp.thumb_op.get(),
        THUMB_ALPHA,
        "a held bar stopped short of full"
    );

    // And back down, to the width it started at.
    clamp.bar_hovered.set(false);
    for _ in 0..60 {
        clamp.update_thumbs(frame());
    }
    assert!((clamp.thumb_w.get() - THUMB_WIDTH).abs() < 0.01);
}
