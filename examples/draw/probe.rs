// Responsibility: A headless smoke test of the page — mounts it, drives the six interactions, and
// reports what layout made of them.

//! The demo's first version panicked on its first frame, in a path parse and then in the reactive
//! runtime, and both are reachable without a GPU: the tree, the scheduler, the segments and the input
//! queue are the engine's, and the renderer is only where the pixels go. So this probe builds the real
//! page, runs frames, and clicks the real buttons.
//!
//! It asserts nothing about how the window *looks* — that is the developer's eye. It asserts that the
//! page composes, that a frame drains without panicking, that a picked shape lands where the camera
//! says, that a zoom step grows it about the viewport's centre, and that the clear button empties the
//! board and puts the camera back.

#[path = "probe_crawl.rs"]
mod crawl;
#[path = "probe_drive.rs"]
mod drive;
#[path = "probe_observe.rs"]
mod observe;

use std::cell::RefCell;
use std::rc::Rc;

use riode::foundation::Point;
use riode::prelude::ResolvedRect;
use riode::reactive::{Cx, ReactiveRuntime};
use draw::zoom::STEP;
use riode::runtime::Engine;

use drive::{click, drag, hover, settle};
use observe::{children, first_mark, grid_offset, near, path_ops};

const VIEW: (u32, u32) = (1200, 800);

fn main() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", draw::Page);
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(VIEW.0)
        .height(VIEW.1)
        .call();
    runtime.borrow_mut().end_build_window(true);

    settle(&mut engine);
    let board = engine.absolute_rect("board").expect("the board mounted");
    println!(
        "board=({:.0},{:.0} {:.0}x{:.0})",
        board.x, board.y, board.width, board.height
    );

    // The chrome's five marks are *files*, drawn by `<svg>` — one `DrawPath` per path in the document,
    // which is how a vendor file becomes ink. Counted rather than eyeballed: a document that failed to
    // parse paints nothing, and every other check here would pass over a blank toolbar.
    //
    // These are now the *only* paths on the screen, which is what the number is worth checking
    // against. The grid used to be the tenth — one `PathData` of two-point squares, re-tessellated
    // whenever the camera moved — and it is a `dots(…)` mask over one quad instead. A count above the
    // documents' means geometry came back somewhere it does not belong.
    let marks = path_ops(&engine);
    println!("board and chrome: {marks} path ops, all of them documents");
    assert!(
        marks >= 5,
        "the five marks drew {marks} path ops; a document that does not parse draws none"
    );
    assert!(
        marks <= 10,
        "{marks} path ops: the five documents are 9 paths, and nothing else on this page is geometry"
    );

    // The grid is the one layer nothing else would notice: it is derived from the camera and the
    // window size, so the version that read the board's resolved box instead subscribed to nothing,
    // found the box empty on the first build and stayed empty for the life of the window. It is also
    // *one* node with no children at all — a quad whose shader holds the dots — where a node per dot
    // would be 1 400 of them, and `lattice` has the tests that say the pitch and the phase are the
    // camera's.
    let grid = children(&engine, "grid");
    println!("grid children={grid}");
    assert!(
        engine.absolute_rect("grid").is_some(),
        "the grid did not mount"
    );
    assert_eq!(
        grid, 0,
        "the grid mounted {grid} children; the lattice is coverage, not one node per dot"
    );

    // Create: the picker button opens the card, and a cell in it places a shape at the board's middle.
    click(&mut engine, "add-shape");
    assert!(
        engine.absolute_rect("picker").is_some(),
        "the picker opened"
    );
    click(&mut engine, "cell-0");
    assert!(
        engine.absolute_rect("picker").is_none(),
        "the card closes once a mark is placed"
    );
    let first = engine
        .absolute_rect("selection-ring")
        .expect("the selection drew the new shape's box");
    let (mx, my) = (board.x + board.width * 0.5, board.y + board.height * 0.5);
    let (cx, cy) = (first.x + first.width * 0.5, first.y + first.height * 0.5);
    println!("shape-0=({cx:.1},{cy:.1}) board middle=({mx:.1},{my:.1})");
    assert!(
        near(cx, mx) && near(cy, my),
        "a picked shape lands at the middle of the board"
    );

    // Select and move: a press selects, and a drag carries the shape by the pointer's displacement.
    let centre =
        |rect: ResolvedRect| Point::new(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    drag(&mut engine, centre(first), (60.0, 0.0));
    let moved = engine
        .absolute_rect("selection-ring")
        .expect("the shape survived");
    println!("moved by {:.1} points", moved.x - first.x);
    assert!(
        near(moved.x - first.x, 60.0) && near(moved.y, first.y),
        "a drag moves the shape by the pointer's displacement"
    );
    assert!(
        engine.absolute_rect("selection-ring").is_some(),
        "the press selected the shape"
    );

    // Resize: the bottom-right handle drags the corner the opposite one anchors.
    let handle = engine
        .absolute_rect("handle-3")
        .expect("the selection drew its handles");
    drag(&mut engine, centre(handle), (40.0, 30.0));
    let resized = engine
        .absolute_rect("selection-ring")
        .expect("the shape survived");
    println!(
        "resized to {:.1}x{:.1} from {:.1}x{:.1}",
        resized.width, resized.height, moved.width, moved.height
    );
    assert!(
        near(resized.width - moved.width, 40.0) && near(resized.height - moved.height, 30.0),
        "a handle drag resizes by the pointer's displacement"
    );
    assert!(
        near(resized.x, moved.x) && near(resized.y, moved.y),
        "the opposite corner holds still"
    );

    // Zoom: a step *glides* — the bar retargets the spring and the camera follows it — so the check is
    // the invariant every frame of the glide has to keep, not the endpoint alone: the board's middle is
    // the point that does not move, and everything else scales about it. Read against the zoom actually
    // reached (`scale`, from the ring) rather than the step's nominal 1.25, which a mid-glide frame has
    // not arrived at yet.
    click(&mut engine, "zoom-in");
    let (cx, cy) = (board.x + board.width * 0.5, board.y + board.height * 0.5);
    let mid = |rect: ResolvedRect| (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    let (bx, by) = mid(resized);
    let mut frames = 0;
    let mut scale = 1.0;
    for _ in 0..40 {
        let ring = engine
            .absolute_rect("selection-ring")
            .expect("the shape survived");
        scale = ring.width / resized.width;
        let (ax, ay) = mid(ring);
        let want = (cx + (bx - cx) * scale, cy + (by - cy) * scale);
        assert!(
            near(ax, want.0) && near(ay, want.1),
            "zoom {scale:.3} is not anchored at the board's middle: the shape's centre is \
             ({ax:.1},{ay:.1}) and the anchor says ({:.1},{:.1})",
            want.0,
            want.1
        );
        frames += 1;
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    println!(
        "after zoom-in: {scale:.3}x after {frames} frames (nominal {STEP})"
    );
    assert!(
        (scale - STEP).abs() < 0.01,
        "the glide settled at {scale:.3}, not the {STEP} the button asked for"
    );
    let zoomed = engine
        .absolute_rect("selection-ring")
        .expect("the shape survived");
    // The shape itself, not only the chrome: the ring is derived from the camera in the demo, while
    // the shape is projected by the engine, and a plane whose camera binding never fired kept
    // painting the frame it was built with — the handles scaled and the shape did not.
    let painted = first_mark(&engine).expect("the shape is on the board");
    println!(
        "zoomed shape: {:.1}x{:.1} painted, {:.1}x{:.1} ring",
        painted.width, painted.height, zoomed.width, zoomed.height
    );
    assert!(
        near(painted.width, zoomed.width) && near(painted.height, zoomed.height),
        "the shape did not follow the camera the ring followed"
    );

    // Pan: a drag on empty canvas carries the world with the pointer, so the shape travels *with* it,
    // and so does the dot grid — the lattice's phase is the world origin's projection, so a pan by a
    // displacement has to move it by exactly that much. Six pans in a row, because a camera that
    // stops taking writes after a gesture is the failure this names: the demo has been reported as
    // "panning stops working for no reason", and one drag cannot tell that from a working one.
    //
    // Nothing observed this until now — the input catcher is a sibling painted *under* the plane, and a
    // plane that swallowed the press would leave the canvas dead while every box still looked right.
    // A press on the canvas deselects, so the shape is read through its *projected* rect rather than
    // through the selection ring: this is the box the renderer paints, which is the thing a pan moves.
    let empty = Point::new(board.x + board.width * 0.5, board.y + 20.0);
    for round in 1..=6 {
        let by = (100.0, 40.0);
        let before_pan = first_mark(&engine).expect("the shape is on the board");
        let grid_before = grid_offset(&engine).expect("the grid's lattice is in the scene");
        drag(&mut engine, empty, by);
        let after_pan = first_mark(&engine).expect("the shape survived the pan");
        let grid_after = grid_offset(&engine).expect("the grid's lattice is in the scene");
        println!(
            "pan {round}: world moved by ({:.1},{:.1}), lattice by ({:.1},{:.1})",
            after_pan.x - before_pan.x,
            after_pan.y - before_pan.y,
            grid_after.0 - grid_before.0,
            grid_after.1 - grid_before.1
        );
        assert!(
            near(after_pan.x - before_pan.x, by.0) && near(after_pan.y - before_pan.y, by.1),
            "pan {round} moved the world by ({:.1},{:.1}), not the pointer's ({:.1},{:.1})",
            after_pan.x - before_pan.x,
            after_pan.y - before_pan.y,
            by.0,
            by.1
        );
        assert!(
            near(grid_after.0 - grid_before.0, by.0) && near(grid_after.1 - grid_before.1, by.1),
            "pan {round} left the dot grid behind: its lattice moved by ({:.1},{:.1})",
            grid_after.0 - grid_before.0,
            grid_after.1 - grid_before.1
        );
    }
    drag(&mut engine, empty, (-600.0, -240.0));

    // The edge crawl: a shape dragged to the board's edge keeps the view travelling while the hand is
    // *still* — the one part of a drag that is time rather than motion. Six frames with no pointer
    // event at all stand in for a held hand, and the lattice has to move on every one of them: a
    // crawl that stops when the hand does is the bug this names.
    let carried = first_mark(&engine).expect("the shape is on the board");
    crawl::held_at_the_edge(&mut engine, board, centre(carried));

    // Hover: every floating control, and the card's cells, so the damage walk sees the marks a pointer
    // leaves behind (the two panics this demo found were both here).
    for key in ["zoom-out", "zoom-in", "recentre", "clear", "add-shape"] {
        hover(&mut engine, key);
    }

    // Clear: the board empties and the view goes back to the centre.
    click(&mut engine, "clear");
    assert!(
        engine.absolute_rect("selection-ring").is_none(),
        "the clear button empties the board"
    );
    // Hot reload: the root factory re-runs under the same stable scope, so the page's state is
    // recalled and the reconciler patches what changed. Twice, because the second is the one that
    // reconciles the page's component node against itself — the first is replacing the mount beneath
    // it — and that hand-over is what dropped the state the page's props still read.
    for round in 1..=2 {
        let factory_runtime = Rc::clone(&runtime);
        engine.set_root_factory(Rc::new(move || {
            let cx = Cx::new(Rc::clone(&factory_runtime));
            cx.enter_keyed("root", draw::Page)
        }));
        engine.queue_full_reload();
        settle(&mut engine);
        click(&mut engine, "add-shape");
        assert!(
            engine.absolute_rect("picker").is_some(),
            "the picker still opens after reload {round}"
        );
        click(&mut engine, "cell-0");
        // State, not merely survival: every earlier round's shape is a value in the page's own
        // signal, so a reload that lost the signal shows up here as a board that lost its rows.
        let kept = children(&engine, "world");
        assert_eq!(
            kept, round,
            "reload {round} kept the {round} shapes the rounds before it placed"
        );
    }
    click(&mut engine, "clear");
    assert!(
        children(&engine, "world") == 0,
        "the controls still drive the page after two reloads"
    );
    println!("probe done: the page mounts, creates, selects, moves, resizes, zooms, hovers, clears and reloads twice");
}
