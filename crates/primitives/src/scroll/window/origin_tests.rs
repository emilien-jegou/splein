// Responsibility: Proof that a window told where its index 0 sits reads the area's offset in that
// space — so a canvas with dead space above its origin windows the cells it is actually showing.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::foundation::ResolvedRect;
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};

use super::super::{ScrollArea, ScrollAxes, ScrollOffsets};
use super::{CoordRange, ScrollTrack, ScrollWindow};

/// A viewport looking at `visible` — a content-space rect — over a two-axis area.
fn area(runtime: &Rc<RefCell<ReactiveRuntime>>, visible: ResolvedRect) -> ScrollArea {
    ScrollArea {
        axes: ScrollAxes::BOTH,
        visible: Signal::new(Rc::clone(runtime), visible),
        viewport: Signal::new(Rc::clone(runtime), visible),
        offset: Signal::new(Rc::clone(runtime), ScrollOffsets::default()),
        max: Signal::new(Rc::clone(runtime), ScrollOffsets::default()),
        reveal: Rc::new(|_, _, _| false),
        scroll_to: Rc::new(|_| {}),
    }
}

/// A 20 px tile grid, 300 × 140 viewport, with two tiles of dead space above and left of index 0.
const TILE: f32 = 20.0;
const SKY: f32 = 2.0 * TILE;

fn windows(runtime: &Rc<RefCell<ReactiveRuntime>>, at: ResolvedRect, origin: bool) -> CoordRange {
    let cx = Cx::new(Rc::clone(runtime));
    cx.enter(|| {
        let mut window = ScrollWindow::cells(
            area(runtime, at),
            ScrollTrack::uniform(TILE),
            ScrollTrack::uniform(TILE),
        )
        .overscan(1);
        if origin {
            window = window.origin(SKY, SKY);
        }
        window.range()
    })
}

fn setup() -> (
    Rc<RefCell<ReactiveRuntime>>,
    riode_core::reactive::AmbientGuard,
) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let guard = riode_core::reactive::ambient_guard(&runtime);
    runtime.borrow_mut().begin_build_window();
    (runtime, guard)
}

/// The bug the origin exists to remove: without it, a canvas scrolled to its own top-left mounts
/// cells offset by the dead space, so the tile at the origin is drawn twice and the band is wrong at
/// both edges.
#[test]
fn a_canvas_scrolled_to_its_origin_windows_its_first_cell() {
    let (runtime, guard) = setup();
    // The viewport sits at content (sky, sky): the canvas's index 0 is at the viewport's top-left.
    let at = ResolvedRect::builder()
        .x(SKY)
        .y(SKY)
        .width(300.0)
        .height(140.0)
        .build();

    let shifted = windows(&runtime, at, true);
    assert_eq!(shifted.rows.start, 0, "row 0 is at the viewport's top");
    assert_eq!(shifted.cols.start, 0, "column 0 is at the viewport's left");
    // 140 px of rows at 20 px each, plus one track of overscan at each end of the band.
    assert_eq!(shifted.rows, 0..9);
    assert_eq!(shifted.cols, 0..17);

    // Without the origin the same viewport reads the content offset as an index offset, which is
    // what leaves the canvas short by `sky`.
    let unshifted = windows(&runtime, at, false);
    assert_eq!(unshifted.rows.start, 1, "off by the dead space, in rows");
    assert_eq!(unshifted.cols.start, 1, "off by the dead space, in columns");

    drop(guard);
}

/// The half-scrolled case, where the viewport straddles the origin: the band is clipped to the pixels
/// on screen rather than mounting a dead space's worth of tracks below the canvas's first cell.
#[test]
fn a_viewport_straddling_the_origin_windows_only_the_pixels_it_covers() {
    let (runtime, guard) = setup();
    // 40 px of dead space, then 100 px of canvas.
    let at = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(300.0)
        .height(140.0)
        .build();

    let shifted = windows(&runtime, at, true);
    assert_eq!(shifted.rows, 0..7, "100 px of rows plus overscan, not 140");
    assert_eq!(
        shifted.cols,
        0..15,
        "260 px of columns plus overscan, not 300"
    );

    drop(guard);
}

/// An origin is a reading of the offset, not a resize: the extent a bounded axis reports is the canvas
/// it covers, so a box that states it hands the viewport the same `max` either way.
#[test]
fn the_origin_does_not_move_the_stated_extent() {
    let (runtime, guard) = setup();
    let at = ResolvedRect::builder()
        .x(SKY)
        .y(SKY)
        .width(300.0)
        .height(140.0)
        .build();
    let cx = Cx::new(Rc::clone(&runtime));
    let (shifted, unshifted) = cx.enter(|| {
        let grid = || (ScrollTrack::uniform(TILE), ScrollTrack::uniform(TILE));
        let (rows, cols) = grid();
        let shifted = ScrollWindow::cells(area(&runtime, at), rows, cols).spans(0..100, 0..100);
        let (rows, cols) = grid();
        let unshifted = ScrollWindow::cells(area(&runtime, at), rows, cols).spans(0..100, 0..100);
        (shifted.extent(), unshifted.extent())
    });
    assert_eq!(shifted, unshifted);
    assert_eq!(shifted, (2000.0, 2000.0));

    drop(guard);
}

/// The rule the deferral exists for: builders run after the window value exists, so the derivation
/// must not be settled before they do. `.span(..)` and `.spans(..)` used to be read by the first
/// evaluation and take effect only when the area next moved — a bounded window that was unbounded
/// for its first frame.
#[test]
fn a_builder_runs_before_the_first_derivation() {
    let (runtime, guard) = setup();
    let at = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(300.0)
        .height(140.0)
        .build();
    let cx = Cx::new(Rc::clone(&runtime));
    let (range, extent) = cx.enter(|| {
        let window = ScrollWindow::cells(
            area(&runtime, at),
            ScrollTrack::uniform(TILE),
            ScrollTrack::uniform(TILE),
        )
        .overscan(0)
        .spans(0..3, 0..4);
        (window.range(), window.extent())
    });
    assert_eq!(range.rows, 0..3, "the row bound is in the first window");
    assert_eq!(range.cols, 0..4, "so is the column bound");
    assert_eq!(extent, (60.0, 80.0), "and so is the extent the box states");

    drop(guard);
}
