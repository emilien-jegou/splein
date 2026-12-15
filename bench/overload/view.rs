// Responsibility: The overload workload's page — a stack of large, semi-transparent quads covering the
// window, so the frame is bound by how much it has to blend rather than by how many nodes it has.

use riode::prelude::*;
use riode::paint::props::{fill, rounded};

/// Quads on screen when the scenario does not scale them.
///
/// Twelve is not a large tree: it is a small tree drawn over itself. That is the point — this workload
/// exists to separate fill rate from node count, and a page whose cost rises with a *dozen* nodes is
/// one where the cost can only be pixels.
const QUADS: usize = 192;
/// Side of one quad, in points. Roughly half the window, so every quad lands mostly on screen and two
/// of them together cover it: the frame is several times overdrawn.
const QUAD: f32 = 520.0;
const QUAD_RADIUS: f32 = 96.0;
/// The quads travel, because a still page is a page a frame can decline to draw.
/// Radians the orbit advances per frame. About six pixels at this window size, which is movement the
/// frame can see: a clock-derived orbit moves a fraction of a pixel per frame on an uncapped window,
/// and a frame whose geometry did not move is a frame that skipped the work being measured.
const ORBIT_STEP_RAD: f64 = 0.02;

const WINDOW_W: f32 = 1024.0;
const WINDOW_H: f32 = 760.0;
const BG: u32 = 0x11131C;
/// Quad inks at a fixed alpha. Blending is what costs, so every quad is translucent: an opaque quad
/// would let a renderer that sorts front-to-back skip the ones behind it, and this workload must not
/// be skippable.
const INKS: [u32; 4] = [0x7FA8FF, 0xFF9F7F, 0x9BE8C7, 0xE0A6FF];
const ALPHA: f32 = 0.28;

/// Quads this run draws: the scenario's `overdraw_quads` parameter, or [`QUADS`].
///
/// Read once by `main` and passed down: this workload is swept by overdraw factor, so its count is
/// the independent variable, and a lookup inside the page would ride along with the thing measured.
pub(crate) fn quads() -> usize {
    riode_bench::count_parameter("overdraw_quads", QUADS)
}

/// Sine and cosine of an angle, in one call each and no dependency.
///
/// The orbit is a circle for the eye and a phase offset for the counters; it is not worth a math crate
/// in a benchmark, and `f64::sin` is in `std`.
fn orbit(index: usize, steps: u64) -> (f32, f32) {
    let phase = steps as f64 * ORBIT_STEP_RAD + (index as f64) * 0.7;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "placement is `f32`; the clock is `f64` and this is the one door between them"
    )]
    let (sine, cosine) = (phase.sin() as f32, phase.cos() as f32);
    (sine, cosine)
}

#[component(name = "overload::Page")]
pub fn Page(count: usize) -> impl IntoElement {
    // The driver is the frame step: the same path in a windowed run and a headless one.
    let steps = use_frame_steps();
    view! {
        <g w="fill" h="fill" fill=BG>
            for index in 0..count {
                <g absolute
                   x={move || WINDOW_W * 0.5 + orbit(index, steps()).1 * WINDOW_W * 0.35 - QUAD * 0.5}
                   y={move || WINDOW_H * 0.5 + orbit(index, steps()).0 * WINDOW_H * 0.35 - QUAD * 0.5}
                   w=QUAD h=QUAD rounded=QUAD_RADIUS
                   fill={Color::hex_alpha(INKS[index % INKS.len()], ALPHA)} />
            }
        </g>
    }
}
