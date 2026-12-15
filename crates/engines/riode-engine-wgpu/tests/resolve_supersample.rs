// Responsibility: Proves a supersampled frame is resolved by averaging it, not by one tap.

//! `render_scale` buys samples. A bilinear tap at the display boundary spends that budget and
//! then hands most of it back: at a ratio of two it reads the single source texel under the
//! destination centre and discards the other three.
//!
//! The scene here is a pattern at the *source* resolution — one device texel on, one off, at a
//! supersampling factor of two, which is one half of a logical pixel per stripe — so the two
//! filters disagree in a way no colour ramp can hide. A single tap lands exactly on a texel
//! centre and reproduces the stripes; an average over the two texels the destination pixel
//! stands for returns one flat tone. The control arm renders the same pattern at a factor of
//! one, where it is a plain one-texel checker in the frame and no filter may flatten it.

use riode_core::foundation::{Color, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};
use riode_primitives::Fill;

const WIDTH: u32 = 96;
const HEIGHT: u32 = 32;
/// One device texel per stripe, in logical pixels: `1 / scale`, so both arms carry a pattern at
/// the source resolution and differ only in how many source texels a destination pixel covers.
fn stripe(scale: f32) -> f32 {
    1.0 / scale
}
/// Where the pattern lives, so the readback's own edges never enter the measurement.
const BAND: (usize, usize) = (16, 80);

/// The whole target. Damage is in device pixels, which is `scale` times the logical surface: a
/// region in logical pixels would repaint a quarter of a supersampled frame.
fn full_damage(scale: f32) -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32 * scale)
            .height(HEIGHT as f32 * scale)
            .build(),
    );
    damage
}

/// A band of alternating one-texel stripes over a black surface.
fn striped(scale: f32) -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(HEIGHT as f32)
            .build(),
        Point::ZERO,
    );
    let mut x = 0.0f32;
    let mut white = true;
    while x < WIDTH as f32 {
        let rect = ResolvedRect::builder()
            .x(x)
            .y(0.0)
            .width(stripe(scale))
            .height(HEIGHT as f32)
            .build();
        chunk.push(SceneCommand::DrawSurface {
            rect,
            extent: rect,
            paint: LayerPaint {
                surface: Some(Fill::solid(if white { 0xFFFFFF } else { 0x000000 }).into()),
                ..LayerPaint::default()
            },
        });
        white = !white;
        x += stripe(scale);
    }
    scene.push_chunk(chunk);
    scene
}

/// The frame's red channel across the band, on one scanline.
fn scan(pixels: &[u8], y: usize) -> Vec<u8> {
    (BAND.0..BAND.1)
        .map(|x| pixels[(y * WIDTH as usize + x) * 4])
        .collect()
}

fn render(scale: f32) -> Vec<u8> {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless_with_scale(WIDTH, HEIGHT, scale)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        // The renderer folds `render_scale` into its own device-per-logical factor here; a window
        // path does the same with the surface's density, and a headless one that skipped it would
        // draw the UI into a corner of the supersampled target.
        renderer.set_scale(1.0);
        let mut readback = ReadbackBuffer::new();
        renderer
            .render_scene_offscreen(&striped(scale), Color::hex(0x000000), &full_damage(scale))
            .expect("render");
        readback.readback_rgba8(renderer.gpu()).expect("readback")
    })
}

/// The swing the pattern has in the frame, as the span of one scanline.
fn swing(values: &[u8]) -> i32 {
    let low = values.iter().copied().min().unwrap_or(0) as i32;
    let high = values.iter().copied().max().unwrap_or(0) as i32;
    high - low
}

/// The exact share of a destination pixel's footprint that a white stripe covers.
///
/// The footprint of destination pixel `x` is `[ratio*x, ratio*(x+1))` in source texels, because
/// the destination centre sits at `ratio*(x + 0.5)`. White stripes are the even indices, so this
/// is a sum of interval overlaps — the area integral the resolve is supposed to compute, in
/// linear light where black is 0 and white is 1.
fn expected_fraction(x: usize, ratio: f64) -> f64 {
    let lo = ratio * x as f64;
    let hi = ratio * (x + 1) as f64;
    let mut covered = 0.0;
    let mut stripe = 0usize;
    while (stripe as f64) < hi {
        if stripe.is_multiple_of(2) {
            let from = (stripe as f64).max(lo);
            let to = ((stripe + 1) as f64).min(hi);
            covered += (to - from).max(0.0);
        }
        stripe += 1;
    }
    covered / (hi - lo)
}

/// The display code a linear value lands on, through the same encode the presentation applies.
fn code(linear: f64) -> f64 {
    let encoded = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    encoded * 255.0
}

/// A supersampled frame must be resolved by integrating the footprint, not by taking a tap.
///
/// The assertion is per pixel and exact: for each destination pixel the resolve must land on the
/// area the stripes cover inside its own footprint — one whole texel and half of each neighbour
/// at a factor of 1.5, one of each at 2. A filtered tap cannot satisfy this, because its weights
/// follow the position of a single sample rather than the extent of the footprint. Both ratios are
/// checked: at 2 the even bilinear weights happen to agree with the box, which is exactly why the
/// defect survived every probe that only looked at a whole-number scale.
#[test]
fn a_supersampled_frame_integrates_its_footprint() {
    // The control: at a factor of one the stripes are the frame, one texel each, and the swing
    // is the full contrast. Without this the other arms could be measuring a blank scene.
    let plain = render(1.0);
    let control = swing(&scan(&plain, HEIGHT as usize / 2));
    assert!(
        control > 200,
        "the control arm swings {control} codes, so these stripes are not one texel wide"
    );

    for ratio in [2.0f64, 1.5] {
        let resolved = scan(&render(ratio as f32), HEIGHT as usize / 2);
        let mut worst = (0.0f64, 0);
        for (index, actual) in resolved.iter().enumerate() {
            let x = BAND.0 + index;
            let expected = code(expected_fraction(x, ratio));
            let error = (f64::from(*actual) - expected).abs();
            if error > worst.0 {
                worst = (error, x);
            }
        }
        println!(
            "control {control} codes, ratio {ratio}: worst pixel is {:.1} codes off at x={}",
            worst.0, worst.1
        );
        assert!(
            worst.0 <= 4.0,
            "at a ratio of {ratio} the resolve is {:.1} codes away from the footprint's own area \
             at x={}: a tap follows a sample, an integral follows the extent",
            worst.0,
            worst.1
        );
    }
}
