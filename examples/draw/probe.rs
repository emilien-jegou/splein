// Responsibility: A headless smoke test of the page — mounts it, runs frames, reports the layout.

//! The demo's first version panicked on its first frame, in a path parse and then in the reactive
//! runtime, and both are reachable without a GPU: the tree, the scheduler and the segments are the
//! engine's, and the renderer is only where the pixels go. So this probe builds the real page, runs
//! frames, and prints what layout made of it.
//!
//! It asserts nothing about how the window *looks* — that is the developer's eye. It asserts that the
//! page composes, that a frame can be drained without panicking, and that the board got a box.

use std::cell::RefCell;
use std::rc::Rc;

use riode::reactive::{Cx, ReactiveRuntime};
use riode::runtime::Engine;

/// How many frames to drain. More than one: a first frame mounts, and the panics this exists to catch
/// arrive on a *later* drain, when a segment rebuilds against state the first frame registered.
const FRAMES: u32 = 8;

const VIEW: (u32, u32) = (1500, 940);

/// The first seeded shape's world corner — `shapes::seed()`'s first entry.
const SEED_0: (f32, f32) = (-330.0, -210.0);

/// One stop per hoverable group, in the order a hand would cross the window: a rail row, the tool
/// pill's shape button, the card's third category, and a cell of the card's grid.
/// The centre of the shape tool in the titlebar pill — the one button that opens and closes the card.
const SHAPES_BUTTON: (f32, f32) = (835.0, 26.0);

const HOVERS: [(&str, (f32, f32)); 4] = [
    ("rail row", (100.0, 118.0)),
    ("tool pill", (857.0, 35.0)),
    ("card category", (660.0, 165.0)),
    ("card cell", (760.0, 155.0)),
];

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

    let mut frames = 0;
    for _ in 0..FRAMES {
        engine.advance(1.0 / 60.0);
        engine.frame();
        frames += 1;
    }

    // The board is the box the projection is relative to, and `shape-0` is the first seed: at
    // `Camera::IDENTITY` the projection is the identity, so the shape must land exactly its world
    // offset inside the board. A wrong sign, a missing board origin or a transform that never
    // reached the compiler moves that one number, and nothing else in the page says so.
    let board = engine.absolute_rect("board").expect("the board mounted");
    let first = engine
        .absolute_rect("shape-0")
        .expect("the seeded shapes mounted");
    for index in 0..6 {
        if let Some(r) = engine.absolute_rect(format!("shape-{index}")) {
            println!(
                "  shape-{index}: x={:.1} y={:.1} w={:.1} h={:.1}",
                r.x, r.y, r.width, r.height
            );
        }
    }
    let want = (board.x + SEED_0.0, board.y + SEED_0.1);
    println!(
        "frames={frames} board=({:.0},{:.0} {:.0}x{:.0}) shape-0 at ({:.1},{:.1}) want ({:.1},{:.1})",
        board.x, board.y, board.width, board.height, first.x, first.y, want.0, want.1
    );
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    if !near(first.x, want.0) || !near(first.y, want.1) {
        println!("probe FAILED: the projection does not put the shape where its world offset says");
        std::process::exit(1);
    }
    // Hover is where the engine's damage pass is strictest: a pointer-enter marks the node it lands
    // on, and the next frame's walk asserts that no pruned subtree was hiding that mark. Each stop
    // below is one hovered group — the rail, the tool pill, the card's categories, its cells — and
    // two frames each, because the mark lands on the first and is consumed on the second.
    for (label, at) in HOVERS {
        engine.queue_pointer_move(at.0, at.1);
        for _ in 0..2 {
            engine.advance(1.0 / 60.0);
            engine.frame();
            frames += 1;
        }
        println!("  hover {label} at ({:.0},{:.0})", at.0, at.1);
    }
    // The card is mounted under a flow node, so closing it starts a *departure* and reopening it
    // takes that departure back — the presence path, and the one place the engine marks a node that
    // nobody paints. Both clicks, then frames enough for a run to start and to be cancelled.
    for round in 0..2 {
        for at in [(SHAPES_BUTTON.0, SHAPES_BUTTON.1)] {
            engine.queue_pointer_down(at.0, at.1);
            engine.queue_pointer_up(at.0, at.1);
        }
        for _ in 0..4 {
            engine.advance(1.0 / 60.0);
            engine.frame();
            frames += 1;
        }
        println!("  toggled the card (round {round})");
    }
    println!(
        "probe done: the page mounts, drains, hovers, toggles, and projects world offsets onto the \
         board ({frames} frames)"
    );
}
