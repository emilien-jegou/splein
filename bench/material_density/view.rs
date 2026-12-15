// Responsibility: The material-density workload's page — a grid of boxes, each carrying the same
// fragment stage, swept in count at a constant covered area.

//! What this workload separates, and why the area is held constant.
//!
//! "Many boxes each with a shader" is three costs wearing one name: the fragment work (pixels
//! covered × overdraw × the program's per-pixel price), the per-box fixed cost (a draw, a 256-byte
//! `ElementGeo` ring slot, a 256-byte-aligned uniform block, a bind), and — for a box that cannot
//! share a draw — the target it needs of its own. A count sweep at *constant* box size grows all
//! three at once and says nothing about which one rose.
//!
//! So the grid holds the covered area fixed: the window is filled to the same fraction whether it
//! carries 32 boxes or 4 096, and boxes shrink as they multiply. Then:
//!
//! - a frame cost **flat in count** is the shader's fill rate, because the pixels never moved;
//! - a frame cost that **rises with count** is per-box overhead, because it rose while the pixels
//!   stayed put;
//! - the delta **between arms at one count** is the fragment price, because only the program changed.
//!
//! The three arms are one axis apart each. `plain` is a fill with no material — the per-box cost
//! floor. `shader` fuses a heavy stage into the same one-pass surface, so it is still a
//! `SurfaceDirect` with `Needs::NONE`, which is exactly the shape the instance lane folds into one
//! draw. `fading` adds `opacity=`, which puts a composite stage on every box: `requires_isolation`
//! then opens a layer pair per box (`foundation/layer_paint.rs::requires_isolation`), and a layered
//! box is a `BeginLayer`/`EndLayer` pair rather than a `SurfaceDirect`, so the lane can never see it.
//! That arm is the shipped card shape, and the reason `material_density` reports `merged_draws` next
//! to `draw_calls`: whether the lane fired is half the answer.

use riode::foundation::{Chain, Geo, Pass, Size};
use riode::paint::props::{fill, opacity, rounded};
use riode::prelude::*;

const WINDOW_W: f32 = 1024.0;
const WINDOW_H: f32 = 760.0;
const BG: u32 = 0x11131C;
/// The pulse's second colour: one step off `BG`, so the frame is forced without the picture moving.
const BG_PULSE: u32 = 0x12141E;
/// What a box is painted with under its material. Dark, so the fragment stage's output is legible.
const INK: u32 = 0x2A3350;
/// Fraction of its cell a box fills. The rest is gutter, which is the point: the batch planner only
/// merges draws whose one-pixel-padded device bounds are disjoint, so overlapping boxes would make
/// every draw an order barrier and the sweep would measure barriers instead of batching.
const FILL_RATIO: f32 = 0.86;
/// Corner radius as a fraction of the box side.
const RADIUS_RATIO: f32 = 0.16;

/// Which material the grid carries. One axis per arm; see the module doc.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Material {
    /// A fill and nothing else: the per-box floor.
    Plain,
    /// The same fill with a heavy stage fused in front of it, still one instanced draw.
    Shader,
    /// The same surface plus `opacity=`, so every box needs a layer of its own.
    Fading,
}

impl Material {
    /// The arm a scenario's last id segment names, or [`Material::Plain`] when it names none.
    pub(crate) fn of(scenario: &str) -> Self {
        match scenario.rsplit('.').next() {
            Some("shader") => Self::Shader,
            Some("fading") => Self::Fading,
            _ => Self::Plain,
        }
    }

    /// The name this arm records as metadata, so a stored run says which one it was.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Shader => "shader",
            Self::Fading => "fading",
        }
    }
}

/// The fragment stage the `shader` and `fading` arms carry.
///
/// Deliberately expensive per *pixel*, not per box: a dependent chain of `sin` calls that the
/// compiler cannot widen, hoist or constant-fold, because each iteration reads the one before it.
/// That is what makes the arm a shader measurement rather than a draw measurement — a cheap stage
/// would be dominated by the raster of the quad itself and every arm would look alike.
#[derive(Clone, Copy, Debug)]
struct Heavy;

/// One dependent `sin` round trip per iteration, accumulated into the payload's colour.
///
/// The iteration count appears once, here, because it is the knob: 64 is ~64 special-function ops
/// per covered pixel, which at this workload's fixed area is a frame's worth of work and not a
/// rounding error. Fewer and the arm stops separating from `plain`.
const HEAVY_WGSL: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    var acc = uniforms.x;
    for (var i: u32 = 0u; i < 64u; i = i + 1u) {
        acc = fract(sin(acc * 12.9898 + f32(i) * 78.233) * 43758.5453);
    }
    (*payload).color = vec4<f32>((*payload).color.rgb * (0.55 + 0.45 * acc), (*payload).color.a);
}
"#;

impl Pass for Heavy {
    fn body(&self) -> &'static str {
        HEAVY_WGSL
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        // One lane, a constant: the stage's cost is the loop, not its input. Left at zero would be
        // just as good a program, and a zero is the value a reader cannot tell from an unwritten
        // lane, so it gets a real number.
        if let Some(seed) = lanes.first_mut() {
            *seed = 0.25;
        }
    }
}

/// One box's box, in the page's own space.
#[derive(Clone, Copy, Debug)]
struct Slot {
    x: f32,
    y: f32,
    side: f32,
}

/// The grid: `count` cells over the window, each holding a box of the same size.
///
/// Columns are chosen from the window's aspect ratio so the cells stay square, which is what keeps
/// the covered area a function of `count` alone and not of how the grid happened to wrap.
fn slots(count: usize) -> Vec<Slot> {
    let count = count.max(1);
    let columns =
        round_columns((count as f32 * WINDOW_W / WINDOW_H).sqrt()).clamp(1, count);
    let rows = count.div_ceil(columns);
    let (columns_f, rows_f) = (as_points(columns), as_points(rows));
    let cell_w = WINDOW_W / columns_f;
    let cell_h = WINDOW_H / rows_f;
    // One side for both axes, from the tighter one: a box that filled its cell on one axis and not
    // the other would make the area depend on the wrap rather than on the count.
    let side = (cell_w.min(cell_h) * FILL_RATIO).max(1.0);
    (0..count)
        .map(|index| {
            let (column_f, row_f) = (as_points(index % columns), as_points(index / columns));
            Slot {
                x: column_f * cell_w + (cell_w - side) * 0.5,
                y: row_f * cell_h + (cell_h - side) * 0.5,
                side,
            }
        })
        .collect()
}

/// A grid count as the `f32` the geometry is computed in.
///
/// A grid count is a scenario parameter bounded by the window's pixels, so the conversion is exact
/// in everything this workload can be asked for.
fn as_points(value: usize) -> f32 {
    value as f32
}

/// The nearest whole column count, floored at one.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a grid coordinate: the count is a scenario parameter, and the window is f32"
)]
fn round_columns(value: f32) -> usize {
    value.round() as usize
}

/// Boxes this run draws: the scenario's `density_boxes` parameter, or [`DEFAULT_BOXES`].
///
/// Read once by `main` and passed down: the sweep is the independent variable, and an environment
/// read inside a box's builder would be the page measuring its own parameter lookup.
pub(crate) fn boxes() -> usize {
    riode_bench::count_parameter("density_boxes", DEFAULT_BOXES)
}

/// Boxes on screen when the scenario does not scale them. Small on purpose: the sweep has to reach
/// a count where per-box overhead is unmistakable, and a ladder starts where the frame is cheap.
const DEFAULT_BOXES: usize = 64;

/// One box, built rather than written in `view!`.
///
/// The `surface` slot is builder-only by the project's own rule — one door per slot, and the DSL
/// door for the surface is `fill=`, which is a stage in it with a name (`group/mod.rs`, the four
/// layer setters). A bench that must attach a *raw* chain therefore has to build the element, and
/// the fallback is the same one every layer setter documents.
fn box_at(slot: Slot, material: Material) -> Element {
    let node = group()
        // An absolute child is placed by its margin against the parent's box, not by `x`/`y`:
        // those are the animation pose, and a grid given only a pose all lands at the origin.
        .absolute(true)
        .ml(slot.x)
        .mt(slot.y)
        .w(slot.side)
        .h(slot.side)
        .prop::<rounded>(slot.side * RADIUS_RATIO)
        .prop::<fill>(Paint::solid(INK));
    let node = match material {
        Material::Plain => node,
        Material::Shader => node.surface(Chain::collect([Heavy])),
        Material::Fading => node
            .surface(Chain::collect([Heavy]))
            // `1.0` would isolate just the same: `requires_isolation` reads the composite chain's
            // existence, never its value. The arm carries a real alpha so the picture and the
            // measurement are the same object.
            .prop::<opacity>(0.88f32),
    };
    node.into_element()
}

#[component(name = "material_density::Page")]
pub fn Page(material: Material, count: usize) -> impl IntoElement {
    // The driver is the frame step, not the clock: every measured frame changes, so the frame is
    // never one the host may decline to draw. It changes one node's fill over the whole window —
    // one binding, one re-emitted chunk, damage covering every box — which is what makes the boxes
    // repaint each frame without any of them being dirtied or relaid out.
    let pulse = use_frame_steps().map(|steps| steps % 2 == 1);
    // Built rather than written in `view!` because a box's material is a chain attached through the
    // builder's `surface` slot, and the macro speaks attributes. The page is the same page.
    let mut page = group()
        .w(Size::fill())
        .h(Size::fill())
        .prop::<fill>(Paint::solid(BG));
    page = page.child(
        group()
            .absolute(true)
            .ml(0.0)
            .mt(0.0)
            .w(WINDOW_W)
            .h(WINDOW_H)
            .prop::<fill>(Prop::Static(Paint::solid(BG)).when(pulse, Paint::solid(BG_PULSE)))
            .into_element(),
    );
    for slot in slots(count) {
        page = page.child(box_at(slot, material));
    }
    page.into_element()
}
