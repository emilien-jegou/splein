// Responsibility: Proves the culling viewport is the logical surface at any supersampling factor, so a
// chunk in the far quadrant is drawn rather than culled.

//! The culling viewport is the rect chunk bounds are tested against. It has to be the same space the
//! bounds are in — logical px — and it has to be the *whole* logical surface: a chunk is skipped when
//! its bounds do not overlap it, so a viewport narrower than the surface drops every chunk in the
//! part it stops short of.
//!
//! `FrameCoverage` is built from `gpu.target / scale`, which is the logical surface at any factor. The
//! culling viewport used to be built from `gpu.config / scale` — the *window* size divided by a factor
//! that already contains the supersampling factor — so at `render_scale = 2` it was half the surface
//! in each axis. Every existing probe ran at the default options, where the two expressions are the
//! same number, which is why nothing showed it.
//!
//! The fixture is one filled rect in the far quadrant and nothing else: if the viewport is short, the
//! rect is culled and the pixel reads the clear colour.

use riode_core::foundation::{Color, LayerPaint, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};
use riode_primitives::Fill;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 200;
/// The clear colour, and the fill of the rect the far quadrant carries.
const BASE: u32 = 0x101014;
const MARK: u32 = 0xFF0000;
/// The far quadrant's rect, logical px. Well past the half-way point the short viewport stopped at,
/// and inside the surface at a supersampling factor of two.
const FAR: (f32, f32, f32, f32) = (240.0, 140.0, 60.0, 50.0);

/// One chunk whose bounds are the far rect and nothing else.
///
/// The bounds have to be the mark's own: culling is per chunk, so a chunk that spans the whole surface
/// survives any viewport that reaches the origin, and the fixture would pass without proving anything.
fn scene() -> Scene {
    let mut scene = Scene::new();
    let (x, y, w, h) = FAR;
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder().x(x).y(y).width(w).height(h).build(),
        Point::ZERO,
    );
    chunk.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::builder().x(x).y(y).width(w).height(h).build(),
        extent: ResolvedRect::builder().x(x).y(y).width(w).height(h).build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(MARK).into()),
            ..LayerPaint::default()
        },
    });
    scene.push_chunk(chunk);
    scene
}

/// Damage covers the target in device px: a logical region would repaint a quarter of a supersampled
/// frame.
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

/// The frame at one supersampling factor, in logical px (`readback` resolves the target back down).
fn render(scale: f32) -> Vec<u8> {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless_with_scale(WIDTH, HEIGHT, scale)
            .await
            .expect("headless WGPU context");
        let mut renderer = WgpuRenderer::new(gpu);
        // A headless context has no window density, so the renderer is told the factor is one and
        // folds `render_scale` in itself — the same arithmetic a window path does with its density.
        renderer.set_scale(1.0);
        let mut readback = ReadbackBuffer::new();
        renderer
            .render_scene_offscreen(&scene(), Color::hex(BASE), &full_damage(scale))
            .expect("render");
        readback.readback_rgba8(renderer.gpu()).expect("readback")
    })
}

/// The red, green and blue of one logical pixel.
fn at(pixels: &[u8], x: u32, y: u32) -> (u8, u8, u8) {
    let index = (y as usize * WIDTH as usize + x as usize) * 4;
    (pixels[index], pixels[index + 1], pixels[index + 2])
}

/// The middle of the far rect, which no short viewport may cull.
#[test]
fn a_chunk_in_the_far_quadrant_survives_supersampling() {
    let pixels = render(2.0);
    let (x, y, w, h) = FAR;
    let (r, g, b) = at(&pixels, (x + w / 2.0) as u32, (y + h / 2.0) as u32);
    assert!(
        r > 200 && g < 60 && b < 60,
        "the mark must be drawn at render_scale 2, got rgb({r}, {g}, {b}) — a culled chunk leaves \
         the clear colour"
    );
}

/// The same fixture at a factor of one, where the culling viewport and the surface are the same
/// number: the control arm that says the fixture draws at all.
#[test]
fn the_same_chunk_draws_at_scale_one() {
    let pixels = render(1.0);
    let (x, y, w, h) = FAR;
    let (r, g, b) = at(&pixels, (x + w / 2.0) as u32, (y + h / 2.0) as u32);
    assert!(
        r > 200 && g < 60 && b < 60,
        "the mark must be drawn at render_scale 1, got rgb({r}, {g}, {b})"
    );
}
