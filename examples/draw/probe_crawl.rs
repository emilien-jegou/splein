// Responsibility: The probe's edge-crawl step — a shape held at the board's edge, and what the view
// does while the hand does not move.

//! One gesture, in frames: press a shape, walk it into the band, and then stop sending anything at
//! all. The crawl is the only interaction the demo has that has to keep going with no input, so the
//! only way to see it is to run frames and watch the camera.

use riode::foundation::Point;
use riode::prelude::ResolvedRect;
use riode::runtime::Engine;

use super::drive::{self, settle};
use super::observe::{first_mark, grid_offset, near};

/// How many frames the hand is held still for.
const HELD: usize = 6;

/// How long a held frame lasts, in milliseconds.
///
/// The crawl is a rate in screen pixels per second, so a probe that ran frames back to back would
/// measure a rate against zero elapsed time. Eight milliseconds is a fast frame, not a paused one.
const HELD_FRAME_MS: u64 = 8;

/// Drags a shape into the left band and holds it there, asserting the view keeps travelling.
pub fn held_at_the_edge(engine: &mut Engine, board: ResolvedRect, grabbed: Point) {
    let edge = Point::new(board.x + 4.0, grabbed.y);
    engine.queue_pointer_move(grabbed.x, grabbed.y);
    engine.queue_pointer_down(grabbed.x, grabbed.y);
    drive::frame(engine);
    // The slop ladder: a drag is recognised once the pointer has travelled far enough, and the
    // gesture is delivered on the sample after that.
    for step in 1..=4 {
        let t = step as f32 / 4.0;
        engine.queue_pointer_move(
            grabbed.x + (edge.x - grabbed.x) * t,
            grabbed.y + (edge.y - grabbed.y) * t,
        );
        drive::frame(engine);
    }

    let mut previous = grid_offset(engine).expect("the grid's lattice is in the scene");
    let mut travelled = 0.0f32;
    for held_frame in 1..=HELD {
        std::thread::sleep(std::time::Duration::from_millis(HELD_FRAME_MS));
        drive::frame(engine);
        let now = grid_offset(engine).expect("the grid's lattice is in the scene");
        let step = now.0 - previous.0;
        println!("held crawl, frame {held_frame}: lattice moved {step:.2} px");
        assert!(
            step > 0.5,
            "frame {held_frame} of a held crawl moved the view {step:.2} px; \
             a crawl that stops when the hand does is the whole bug"
        );
        travelled += step;
        previous = now;
    }

    let during = first_mark(engine).expect("the shape survived the crawl");
    let behind = (during.x + during.width * 0.5) - edge.x;
    println!("held crawl travelled {travelled:.1} px; the shape trails the hand by {behind:.1}");
    // One frame, not more: geometry is published after layout and the camera the crawl wrote lands
    // in the next frame's projection, so the shape is placed against a projection one step behind.
    // What must not happen is the shape *accumulating* a lag — the version this replaced left it
    // behind by the whole crawl, because no crawl ran at all.
    assert!(
        behind.abs() <= travelled / HELD as f32 + 1.0,
        "the crawl left the shape {behind:.1} px behind the finger, more than one frame ({:.1})",
        travelled / HELD as f32
    );
    assert!(near(during.y + during.height * 0.5, edge.y), "the crawl moved the shape sideways");
    engine.queue_pointer_up(edge.x, edge.y);
    settle(engine);
}
