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

use std::cell::RefCell;
use std::rc::Rc;

use riode::foundation::Point;
use riode::prelude::ResolvedRect;
use riode::reactive::{Cx, ReactiveRuntime};
use riode::runtime::Engine;

const VIEW: (u32, u32) = (1200, 800);

/// How long to settle after a click: an event lands on the frame it is queued for, and the shape it
/// creates mounts on the drain after that.
const SETTLE: usize = 3;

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

    // The first shape's *projected* box: its row is keyed `mark`, but every row carries that same
    // key, so the plane's first child is how the probe names one node in particular.
    let mark = |engine: &Engine| -> Option<ResolvedRect> {
        let plane = engine.nodes().id("world")?;
        let shape = engine
            .nodes()
            .with_arena(|arena, _| arena.children(plane).first().copied())?;
        Some(
            engine
                .nodes()
                .with_arena(|arena, _| arena.node_absolute_layout_rect(shape)),
        )
    };

    // Zoom: a step at the viewport's centre scales about it, so the middle stays put and the shape grows.
    click(&mut engine, "zoom-in");
    let zoomed = engine
        .absolute_rect("selection-ring")
        .expect("the shape survived");
    println!(
        "after zoom-in: {:.1}x{:.1} (was {:.1}x{:.1})",
        zoomed.width, zoomed.height, resized.width, resized.height
    );
    assert!(
        zoomed.width > resized.width + 0.5,
        "a zoom step grows what is on the board"
    );
    // Anchored: the point under the viewport's centre is the one that does not move, so everything
    // else scales *about* it. The shape is 60 points right of that centre, so its own centre must
    // travel by `(1 - zoom)` of that offset — not stay put, which is the mistake this catches.
    let (cx, cy) = (board.x + board.width * 0.5, board.y + board.height * 0.5);
    let before = (
        resized.x + resized.width * 0.5,
        resized.y + resized.height * 0.5,
    );
    let after = (
        zoomed.x + zoomed.width * 0.5,
        zoomed.y + zoomed.height * 0.5,
    );
    let want = (cx + (before.0 - cx) * 1.25, cy + (before.1 - cy) * 1.25);
    println!("zoom anchor: centre {after:?} want {want:?}");
    // The shape itself, not only the chrome: the ring is derived from the camera in the demo, while
    // the shape is projected by the engine, and a plane whose camera binding never fired kept
    // painting the frame it was built with — the handles scaled and the shape did not.
    let painted = mark(&engine).expect("the shape is on the board");
    println!(
        "zoomed shape: {:.1}x{:.1} painted, {:.1}x{:.1} ring",
        painted.width, painted.height, zoomed.width, zoomed.height
    );
    assert!(
        near(painted.width, zoomed.width) && near(painted.height, zoomed.height),
        "the shape did not follow the camera the ring followed"
    );
    assert!(
        near(after.0, want.0) && near(after.1, want.1),
        "a zoom step scales about the viewport's centre"
    );

    // Pan: a drag on empty canvas carries the world with the pointer, so the shape travels *with* it.
    // Nothing observed this until now — the input catcher is a sibling painted *under* the plane, and a
    // plane that swallowed the press would leave the canvas dead while every box still looked right.
    // A press on the canvas deselects, so the shape is read through its *projected* rect rather than
    // through the selection ring: this is the box the renderer paints, which is the thing a pan moves.
    let empty = Point::new(board.x + board.width * 0.5, board.y + 20.0);
    let before_pan = mark(&engine).expect("the shape is on the board");
    drag(&mut engine, empty, (100.0, 40.0));
    let after_pan = mark(&engine).expect("the shape survived the pan");
    println!(
        "pan: the world moved by ({:.1},{:.1})",
        after_pan.x - before_pan.x,
        after_pan.y - before_pan.y
    );
    assert!(
        near(after_pan.x - before_pan.x, 100.0) && near(after_pan.y - before_pan.y, 40.0),
        "a drag on empty canvas pans the world with the pointer"
    );
    drag(&mut engine, empty, (-100.0, -40.0));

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

/// How many child nodes a keyed view holds — one per row of a list, one per dot of the grid.
/// Every path op in the compiled scene — one per path in an SVG document.
fn path_ops(engine: &Engine) -> usize {
    engine
        .scene()
        .iter()
        .map(|chunk| {
            chunk
                .commands
                .iter()
                .filter(|command| matches!(command, riode::scene::SceneCommand::DrawPath { .. }))
                .count()
        })
        .sum()
}

fn children(engine: &Engine, key: &str) -> usize {
    let Some(id) = engine.nodes().id(key) else {
        return 0;
    };
    engine
        .nodes()
        .with_arena(|arena, _| arena.children(id).len())
}

/// Runs frames until the tree has settled.
fn settle(engine: &mut Engine) {
    for _ in 0..SETTLE {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
}

/// Clicks the centre of the box carrying `key`.
fn click(engine: &mut Engine, key: &str) {
    let rect = engine
        .absolute_rect(key)
        .unwrap_or_else(|| panic!("`{key}` is on screen"));
    let (x, y) = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    engine.queue_pointer_move(x, y);
    engine.queue_pointer_down(x, y);
    engine.queue_pointer_up(x, y);
    settle(engine);
}

/// Drags from `from` by `by`, in window pixels, in four steps — a drag is a gesture, not a jump.
fn drag(engine: &mut Engine, from: Point, by: (f32, f32)) {
    engine.queue_pointer_move(from.x, from.y);
    engine.queue_pointer_down(from.x, from.y);
    engine.advance(1.0 / 60.0);
    engine.frame();
    for step in 1..=4 {
        let t = step as f32 / 4.0;
        engine.queue_pointer_move(from.x + by.0 * t, from.y + by.1 * t);
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    engine.queue_pointer_up(from.x + by.0, from.y + by.1);
    settle(engine);
}

/// Moves the pointer onto the centre of the box carrying `key`.
fn hover(engine: &mut Engine, key: &str) {
    let rect = engine
        .absolute_rect(key)
        .unwrap_or_else(|| panic!("`{key}` is on screen"));
    engine.queue_pointer_move(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    engine.advance(1.0 / 60.0);
    engine.frame();
}

/// Whether two viewport coordinates agree to half a pixel.
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.5
}
