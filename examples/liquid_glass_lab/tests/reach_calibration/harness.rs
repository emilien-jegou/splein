// Responsibility: Renders arms of the calibration scene and finds the smallest reach that matches
// the oracle.

use riode::foundation::{Color, LayerPaint, ResolvedRect};
use riode::render::DamageRegion;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};

use super::scene::{scene, Card, Page, H, HISTORY, HISTORY_REACH, W};

/// How much larger the oracle's reach is than the declared one.
pub(super) const ORACLE_MARGIN: f32 = 64.0;
/// Scan granularity, logical px. The assertions allow one step of slack for it.
pub(super) const STEP: f32 = 2.0;
/// A channel that differs by more than this is a visible difference, not rounding between two
/// capture sizes. `CLEAN` answers *is the frame defect-free*; `BLENDED` is one 8-bit step and
/// answers *is the contaminated band gone*. The boundary between the copied region and the slot's
/// history is bilinearly blended, so contamination fades over a few pixels instead of stopping —
/// the two bars bracket that fade rather than pin one number to it.
const CLEAN: i32 = 1;
const BLENDED: i32 = 8;

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(W as f32)
            .height(H as f32)
            .build(),
    );
    damage
}

pub(super) struct Harness {
    renderer: WgpuRenderer,
    readback: ReadbackBuffer,
}

impl Harness {
    pub(super) fn new() -> Self {
        let gpu =
            pollster::block_on(WgpuContext::init_headless(W, H)).expect("headless WGPU context");
        Self {
            renderer: WgpuRenderer::new(gpu),
            readback: ReadbackBuffer::new(),
        }
    }

    fn draw(&mut self, scene: &riode::scene::scene::Scene, clear: u32) -> Vec<u8> {
        self.renderer
            .render_scene_offscreen(scene, Color::hex(clear), &full_damage())
            .expect("render");
        self.readback
            .readback_rgba8(&self.renderer.gpu())
            .expect("readback")
    }

    /// The card at `inset`, over the stripes, rendered after a magenta page.
    ///
    /// The history frame is not optional: a pooled snapshot slot keeps whatever it held, and
    /// without a colour no measured frame contains, a tap outside the capture reads a picture
    /// that looks like the right one.
    fn frame(&mut self, paint: &dyn Fn(f32) -> LayerPaint, inset: f32, card: Card) -> Vec<u8> {
        let hostile = paint(HISTORY_REACH);
        self.draw(
            &scene(&|_| hostile.clone(), 0.0, card, Page::History),
            HISTORY,
        );
        self.draw(&scene(paint, inset, card, Page::Stripes), 0x101014)
    }
}

/// The worst channel difference between two frames, or `None` when they agree within `tolerance`.
fn worst_difference(a: &[u8], b: &[u8], tolerance: i32) -> Option<i32> {
    let mut worst = 0;
    for (left, right) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        for channel in 0..4 {
            let delta = (left[channel] as i32 - right[channel] as i32).abs();
            worst = worst.max(delta);
        }
    }
    (worst > tolerance).then_some(worst)
}

/// The reaches a port is reported at: the smallest whose frame is *clean*, and the smallest whose
/// frame is no longer *blended*. See [`CLEAN`] and [`BLENDED`].
#[derive(Clone, Copy)]
pub(super) struct Reached {
    pub clean: Option<f32>,
    pub blended: Option<f32>,
}

/// Scans the reaches below `declared + 8` for the two bars.
///
/// `clean` is `None` when even `declared + 8` disagrees beyond one code: the port under-declares
/// its reach, and the declared capture does not contain what its shader reads.
fn minimum_inset(
    harness: &mut Harness,
    paint: &dyn Fn(f32) -> LayerPaint,
    declared: f32,
    card: Card,
    oracle: &[u8],
) -> Reached {
    let mut needs = Reached {
        clean: None,
        blended: None,
    };
    let mut inset = 0.0;
    while inset <= declared + 8.0 {
        let frame = harness.frame(paint, inset, card);
        if needs.blended.is_none() && worst_difference(&frame, oracle, BLENDED).is_none() {
            needs.blended = Some(inset);
        }
        if needs.clean.is_none() && worst_difference(&frame, oracle, CLEAN).is_none() {
            needs.clean = Some(inset);
        }
        if needs.clean.is_some() && needs.blended.is_some() {
            break;
        }
        inset += STEP;
    }
    needs
}

/// Measures one port on one card against its own oracle.
pub(super) fn measure(
    name: &str,
    declared: f32,
    paint: &dyn Fn(f32) -> LayerPaint,
    card: Card,
) -> Reached {
    let mut harness = Harness::new();
    let oracle = harness.frame(paint, declared + ORACLE_MARGIN, card);
    // The oracle must be stable: a frame that changes with a larger reach means nothing below it
    // can be trusted, and it would mean a tap beyond the margin.
    let wider = harness.frame(paint, declared + ORACLE_MARGIN * 2.0, card);
    assert!(
        worst_difference(&oracle, &wider, CLEAN).is_none(),
        "{name} at {}x{}: the oracle is not stable — a reach of +{ORACLE_MARGIN} and +{} \
         disagree, so the port taps further than {} px",
        card.w,
        card.h,
        ORACLE_MARGIN * 2.0,
        declared + ORACLE_MARGIN
    );
    let needs = minimum_inset(&mut harness, paint, declared, card, &oracle);
    let Some(clean) = needs.clean else {
        panic!(
            "{name} at {}x{}: no reach up to {declared} + 8 px reproduces the oracle, so this \
             port under-declares its sampling reach and its outermost band reads the slot's \
             history",
            card.w, card.h
        );
    };
    println!(
        "{name:>8} {}x{}: declared {declared:>5.0} px, clean at {clean:>5.0} px, blended until \
         {:>5.0} px",
        card.w,
        card.h,
        needs.blended.unwrap_or(clean)
    );
    needs
}
