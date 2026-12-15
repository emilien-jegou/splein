// Responsibility: The stress workload's pages — five shapes that make a frame expensive, at sizes
// chosen to hurt, with no quiet corner anywhere in the ladder.
//!
//! The rest of the suite climbs one axis from a cheap default and finds where a frame starts to bend.
//! These start where those end: the cheapest rung of every arm is already hundreds of elements, and
//! the point is to find the cliff rather than the slope.
//!
//! Every arm carries two facts a product page has and a synthetic grid does not, because both change
//! which code path the frame takes:
//!
//! - **Every element has its own colour.** A page of one style lets a batch lane collapse the frame
//!   to a handful of draws; a page where every box is its own colour is what a real interface looks
//!   like once anything is data-driven, and it means every element stages its own uniforms.
//! - **Something moves every frame.** A still page is a page a frame may decline to draw. Every arm
//!   is driven by `use_frame_steps()`, so the measured window is all work and no idle.
//!
//! The arms are deliberately different resources:
//!
//! - `overdraw` — fill rate: full-window quads each running a 64-iteration dependent fragment chain.
//! - `swarm` — paint and layout: hundreds of coloured boxes, every box resized by the frame step.
//! - `nest` — the compile and layout walks: a thousand-deep chain of 1px-bordered concentric boxes,
//!   every level its own colour, which is where a per-node walk that recurses turns quadratic.
//! - `reorder` — reconciliation and motion: a keyed list whose order changes every frame, and every
//!   row that is displaced springs from where it was to where layout now puts it.
//! - `storm` — everything at once: a reordering list of nested rows carrying text, under a root whose
//!   width changes every frame, so reorder, reflow, reshape and repaint all land in one frame.

use riode::foundation::{Chain, Geo, Pass, Size};
use riode::paint::props::{fill, stroke};
use riode::prelude::*;

pub(crate) const WINDOW_W: f32 = 1024.0;
pub(crate) const WINDOW_H: f32 = 760.0;
pub(crate) const BG: u32 = 0x0B0D14;
/// One step off `BG`: the frame-forcing change, invisible in the picture.
const BG_PULSE: u32 = 0x0C0E16;
const TEXT_INK: u32 = 0xD8E2FA;
/// Alpha every overdraw quad blends through. An opaque quad is one a renderer may skip.
const INK_ALPHA: f32 = 0.22;

/// The fragment stage every overdraw quad runs: a dependent chain the compiler cannot widen, hoist
/// or constant-fold, because each iteration reads the one before it.
///
/// 64 `sin` round trips per covered pixel. At the default quad count that is a full window covered
/// sixty-four times — tens of millions of dependent special-function calls per frame.
const FURNACE_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    var acc = uniforms.x;
    for (var i: u32 = 0u; i < 64u; i = i + 1u) {
        acc = fract(sin(acc * 12.9898 + f32(i) * 78.233) * 43758.5453);
    }
    (*payload).color = vec4<f32>((*payload).color.rgb * (0.55 + 0.45 * acc), (*payload).color.a);
}
"#;

struct Furnace;

impl Pass for Furnace {
    fn body(&self) -> &'static str {
        FURNACE_WGSL
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        if let Some(seed) = lanes.first_mut() {
            *seed = 0.25;
        }
    }
}

/// Full-window quads the `overdraw` arm stacks.
pub(crate) fn quads() -> usize {
    riode_bench::count_parameter("stress_quads", 48)
}

/// Elements the `swarm` and `reorder` arms carry.
///
/// Eight hundred is not a stress number because it is large; it is a stress number because it is a
/// *product* number — a file grid, a log, a table — at a size every frame has to walk.
pub(crate) fn count() -> usize {
    riode_bench::count_parameter("stress_count", 800)
}

/// Depth the `nest` arm nests to. The tree is a chain, so node count is linear in it.
pub(crate) fn depth() -> usize {
    riode_bench::count_parameter("stress_depth", 1_024)
}

/// Width of the border every nesting level draws, in points, and the gap between one level and the
/// next: a level's box is exactly its parent's, inset by `BORDER` on each side.
const BORDER: f32 = 1.0;
/// Leaf boxes carried beside the chain at every level, so the tree branches instead of being a rope.
const LEAVES: usize = 2;
/// Nesting depth of one `storm` row. Fixed, not the ladder's knob: `storm` sweeps row count, and a
/// row a thousand boxes deep would fail its cheapest rung for a reason another arm already proves.
const STORM_ROW_DEPTH: usize = 4;
/// Height of one row of the reordering list.
const ROW_H: f32 = 26.0;

/// Which page this run draws.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Arm {
    Overdraw,
    Swarm,
    Nest,
    Reorder,
    Storm,
}

impl Arm {
    pub(crate) fn of(scenario: &str) -> Self {
        if scenario.ends_with("scenario.overdraw") {
            Self::Overdraw
        } else if scenario.ends_with("scenario.swarm") {
            Self::Swarm
        } else if scenario.ends_with("scenario.nest") {
            Self::Nest
        } else if scenario.ends_with("scenario.reorder") {
            Self::Reorder
        } else {
            Self::Storm
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Overdraw => "overdraw",
            Self::Swarm => "swarm",
            Self::Nest => "nest",
            Self::Reorder => "reorder",
            Self::Storm => "storm",
        }
    }
}

/// A colour that is a function of the element's identity, so no two elements in a frame agree.
///
/// Every box being its own colour is what a data-driven page looks like, and it is what keeps the
/// frame honest: a page of one style is one a batch lane can collapse, and the point here is a frame
/// that cannot be.
fn hue(id: usize) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a 24-bit colour: the low three bytes of the product are the whole value"
    )]
    let spin = (id as u32).wrapping_mul(2_654_435_761) >> 8;
    0x101820 | (spin & 0x00EF_EF)
}

/// One page, at the sizes the scenario set.
#[component(name = "stress::Page")]
pub(crate) fn Page(arm: Arm, count: usize, depth: usize) -> impl IntoElement {
    // The driver is the frame step, never the clock: an uncapped window takes the time its work
    // takes, so a clock-derived step would skip frames and then measure the ones it skipped.
    let steps = use_frame_steps();
    match arm {
        Arm::Overdraw => overdraw_page(count).into_element(),
        Arm::Swarm => swarm_page(count, steps).into_element(),
        Arm::Nest => nest_page(depth).into_element(),
        Arm::Reorder => reorder_page(count, steps, 0).into_element(),
        Arm::Storm => reorder_page(count, steps, STORM_ROW_DEPTH).into_element(),
    }
}

/// The root every arm shares: full window, and one full-window fill that changes every frame so no
/// measured frame is one the host may decline to draw.
fn root(steps: Signal<u64>) -> GroupElement {
    let pulse = steps.map(|steps| steps % 2 == 1);
    group()
        .w(Size::fill())
        .h(Size::fill())
        .prop::<fill>(Prop::Static(Paint::solid(BG)).when(pulse, Paint::solid(BG_PULSE)))
}

/// Fill rate: `count` full-window quads, each with the dependent chain, each its own colour.
fn overdraw_page(count: usize) -> GroupElement {
    let steps = use_frame_steps();
    let mut page = root(steps);
    for quad in 0..count {
        page = page.child(
            group()
                .absolute(true)
                .ml(0.0)
                .mt(0.0)
                .w(WINDOW_W)
                .h(WINDOW_H)
                .prop::<fill>(Paint::solid(Color::hex_alpha(hue(quad), INK_ALPHA)))
                .surface(Chain::collect([Furnace])),
        );
    }
    page
}

/// Paint and layout: `count` coloured boxes in a grid that re-solves every frame.
///
/// Each box's width and height are functions of the frame step, so the frame does not merely repaint
/// the boxes — it lays them out again. A pose-only animation would let the engine skip layout; this
/// one cannot be skipped.
fn swarm_page(count: usize, steps: Signal<u64>) -> Element {
    let mut grid = group().col().w(Size::fill()).h(Size::fill()).p(2.0).gap(0.0);
    for index in 0..count {
        // The box's own size is a sawtooth in the frame step: every box changes every frame, and the
        // change is in geometry rather than in the pose, which is the difference between a repaint
        // and a reflow.
        let side = steps.map(move |steps| {
            let phase = as_points((steps + index as u64) % 5);
            10.0 + phase * 4.0
        });
        let colour = hue(index);
        grid = grid.child(
            group()
                .col()
                .w(side.clone())
                .h(side)
                .prop::<fill>(Paint::solid(colour))
                .child(
                    view! {
                        <text fs=7.0 color=TEXT_INK>{format!("{index:04}")}</text>
                    }
                    .into_element(),
                ),
        );
    }
    root(steps).child(grid).into_element()
}

/// Boxes in boxes, [`BORDER`] apart, `depth` levels deep: a tunnel of concentric one-point borders.
///
/// The chain is *built with a loop, not with a call per level*. The recursive shape — each level
/// calling the next — overflowed the 8 MB main-thread stack at 256 levels before the app ever drew a
/// frame: `GroupElement` is a wide by-value builder, so every level cost tens of kilobytes of stack.
/// A stress arm that dies in its own constructor measures the constructor. The tree it *produces* is
/// still `depth` levels deep, which is what the engine's walks have to survive.
///
/// Every level holds one continuation child plus [`LEAVES`] leaves, so the tree is linear in `depth`
/// rather than `4^depth`, and what is *not* linear is the work a walk does per node: a thousand-deep
/// subtree is where a recursive place, clip, damage or replay pass turns quadratic.
///
/// Sizes are explicit rather than `fill`. A `fill` child divides what its parent has, so the subtree
/// reaches zero height after three levels and layout culls everything below — the first version of
/// this arm measured a 65 536-node tree that layout had already flattened to 39 ops. The size floor
/// is a clamp here, not a stop: the window runs out of room after ~380 borders, and a box clamped to
/// one point is still a node every walk has to visit.
///
/// Each level fills semi-transparent and strokes opaque, so nothing in the frame is a quad a renderer
/// may skip: the fills blend a thousand deep, and every level's border is its own band drawn above
/// its children. Both are measured — at depth 512 the frame is 3 076 ops and 3 076 draws, one pass,
/// with `raster_ns` at 10.3 ms of 11.9 ms: a chain this deep is fill, not walk.
fn nest(depth: usize) -> GroupElement {
    let mut node = shell(depth);
    for level in (0..depth).rev() {
        let mut parent = shell(level).child(node);
        for leaf in 0..LEAVES {
            parent = parent.child(leaf_box(level, leaf));
        }
        node = parent;
    }
    node
}

/// One level's own box: the window inset by [`BORDER`] per level, semi-transparent fill, opaque band.
fn shell(level: usize) -> GroupElement {
    let inset = 2.0 * BORDER * as_points(u64::try_from(level).unwrap_or(u64::MAX));
    group()
        .col()
        .ml(BORDER)
        .mt(BORDER)
        .w((WINDOW_W - inset).max(BORDER))
        .h((WINDOW_H - inset).max(BORDER))
        .prop::<fill>(Paint::solid(Color::hex_alpha(hue(level), NEST_ALPHA)))
        .prop::<stroke>((BORDER, Color::from(hue(level ^ 0x00C0_30))))
}

/// A small sibling beside the chain, so the tree branches: two nodes a level, not one.
fn leaf_box(level: usize, leaf: usize) -> GroupElement {
    group()
        .w(BORDER * 8.0)
        .h(BORDER * 8.0)
        .prop::<fill>(Paint::solid(Color::hex_alpha(hue(level + leaf + 1), NEST_ALPHA)))
        .prop::<stroke>((BORDER, Color::from(hue(level + leaf))))
}

/// Alpha every level's fill blends through. An opaque fill is the one a renderer may write over
/// instead of blending, and the arm is about the fill it does.
const NEST_ALPHA: f32 = 0.35;

fn nest_page(depth: usize) -> GroupElement {
    let steps = use_frame_steps();
    root(steps).child(nest(depth))
}

/// One row of the reordering list: an identity, a colour, and a label.
#[derive(Clone, PartialEq)]
struct Row {
    id: usize,
    colour: u32,
    label: String,
    depth: usize,
}

/// The list's contents at one frame step: every row, rotated by one place per frame.
///
/// A rotation is the cheapest permutation that moves *every* row, which is what makes this a
/// reorder measurement rather than a scroll: each frame every key lands on a different row index, so
/// reconciliation has to move every child and the motion system has to spring every displaced row
/// from where it was to where layout now puts it. A shuffle would move the same rows and cost more
/// to produce, so it would measure the permutation rather than the frame.
fn rows(count: usize, depth: usize, steps: u64) -> Vec<Row> {
    let shift = usize::try_from(steps % count.max(1) as u64).unwrap_or(0);
    (0..count)
        .map(|slot| {
            let id = (slot + count - shift) % count;
            Row {
                id,
                colour: hue(id),
                label: format!("{id:05} pack my box with five dozen liquor jugs"),
                depth,
            }
        })
        .collect()
}

/// Reconciliation and motion: a keyed list whose order changes every frame.
///
/// `depth` above zero nests two levels of box inside every row, so the storm arm's rows are trees
/// with text at the leaf and a reorder on top of them.
fn reorder_page(count: usize, steps: Signal<u64>, depth: usize) -> Element {
    let items = steps.map(move |steps| rows(count, depth, steps));
    // The storm arm's deep resize: the root's width is a sawtooth in the frame step, so every row
    // re-solves against a new available width while the order is changing.
    let width = steps.map(|steps| 520.0 + as_points((steps % 4) * 120));
    view! {
        <col w=width h="fill" fill=BG>
            for (_index, row) in items key={.id} {
                <row w="fill" h=ROW_H fill=row.colour>
                    <text fs=10.0 color=TEXT_INK>{row.label}</text>
                    {nest(row.depth)}
                </row>
            }
        </col>
    }
    .into_element()
}

/// A `u64` count as the `f32` a geometry prop takes, through one named door.
#[expect(
    clippy::cast_precision_loss,
    reason = "the count is a small whole number of points; the geometry pipeline is f32"
)]
fn as_points(value: u64) -> f32 {
    value as f32
}
