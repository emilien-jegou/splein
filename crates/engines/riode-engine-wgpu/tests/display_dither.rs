// Responsibility: Proves the present blit dithers its 8-bit quantization, without brightening it.

//! A flat colour that lands exactly on an 8-bit code cannot show whether the display path dithers:
//! it renders as that one code either way. So the scene here puts a half-opacity layer over black,
//! which lands a flat patch *between* two codes — where a plain truncation writes one code and a
//! dithered path writes both, in a screen-stable pattern, with the mean unchanged.
//!
//! That is the whole claim of II.7.7: the last step of the frame throws precision away, and a
//! half-LSB of ordered noise is what turns a visible band into invisible noise.

use riode_core::foundation::{Chain, Color, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::{LayerId, SceneCommand};
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};
use riode_primitives::{effects::Opacity, Fill};

const WIDTH: u32 = 128;
const HEIGHT: u32 = 64;
/// Flat grey at half opacity over black: encoding lands between codes 94 and 95, not on either.
const HALF_GREY: u32 = 0x808080;
const OPACITY: f32 = 0.5;

fn surface() -> ResolvedRect {
    ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(WIDTH as f32)
        .height(HEIGHT as f32)
        .build()
}

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(surface());
    damage
}

/// One isolating layer, half opacity, filled flat grey over the cleared black surface.
fn scene_with_half_grey() -> Scene {
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(surface(), Point::ZERO);
    chunk.push(SceneCommand::BeginLayer {
        id: LayerId(1),
        rect: surface(),
        extent: surface(),
        paint: LayerPaint {
            surface: Some(Fill::solid(HALF_GREY).into()),
            composite: Some(Chain::from(Opacity::new(OPACITY))),
            ..LayerPaint::default()
        },
    });
    chunk.push(SceneCommand::EndLayer { id: LayerId(1) });
    scene.push_chunk(chunk);
    scene
}

fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let slice = &pixels[(y * WIDTH as usize + x) * 4..][..4];
    [slice[0], slice[1], slice[2], slice[3]]
}

/// The code this flat patch encodes to, computed the way the display path does: decode the sRGB
/// hex to linear, scale by the layer's opacity, encode back, scale to a code.
fn expected_code() -> f32 {
    let channel = (HALF_GREY >> 16 & 0xFF) as f32 / 255.0;
    let linear = if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    };
    let composited = linear * OPACITY;
    let encoded = if composited <= 0.0031308 {
        composited * 12.92
    } else {
        1.055 * composited.powf(1.0 / 2.4) - 0.055
    };
    encoded * 255.0
}

#[test]
fn a_flat_patch_between_two_codes_is_written_as_both_of_them() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(WIDTH, HEIGHT)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        let mut readback = ReadbackBuffer::new();

        renderer
            .render_scene_offscreen(
                &scene_with_half_grey(),
                Color::hex(0x000000),
                &full_damage(),
            )
            .expect("render");
        let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");

        // A flat interior patch, away from the layer's edges.
        let mut codes: Vec<u8> = Vec::new();
        let mut sum = 0u64;
        let mut count = 0u64;
        for y in 8..HEIGHT as usize - 8 {
            for x in 8..WIDTH as usize - 8 {
                let red = pixel(&pixels, x, y)[0];
                codes.push(red);
                sum += red as u64;
                count += 1;
            }
        }
        codes.sort_unstable();
        codes.dedup();

        let expected = expected_code();
        let mean = sum as f32 / count as f32;
        assert!(
            (expected - expected.round()).abs() > 0.05,
            "the fixture is on a code boundary ({expected:.3}); it cannot distinguish a dithered \
             path from a truncated one"
        );
        assert_eq!(
            codes.len(),
            2,
            "a flat patch that encodes between two codes must be written as both of them; got {codes:?} \
             for an expected code of {expected:.3}"
        );
        assert_eq!(
            codes[1] - codes[0],
            1,
            "the two codes must be neighbours: the dither is half an LSB, not a visible pattern"
        );
        assert!(
            (mean - expected).abs() < 1.0,
            "the dither must move the quantization threshold, not the frame: mean {mean:.2} against \
             an encoded code of {expected:.3}"
        );

        // The pattern is screen-space, so an unchanged frame is deterministic: a dither that moved
        // with the content would show up as flicker on a still scene.
        let first = pixels.clone();
        renderer
            .render_scene_offscreen(
                &scene_with_half_grey(),
                Color::hex(0x000000),
                &full_damage(),
            )
            .expect("render again");
        let again = readback.readback_rgba8(renderer.gpu()).expect("readback");
        assert_eq!(first, again, "an unchanged frame must dither identically");
    });
}
