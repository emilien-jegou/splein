// Responsibility: Proof that a mutable handle costs one texture across many frames, and draws the last one written.

//! The claim `roadmap/video.md` p1 makes, measured: a stream of frames through one `SceneImage` is
//! **one** texture and **one** bind group for the life of the handle, and the frame on screen is the
//! last one written.
//!
//! The counter is the engine's own `texture_objects`, not a wgpu census: the point is that the texture
//! cache stopped allocating per frame, and the report is what says so. Before `SceneImage`, eight
//! frames were eight cache keys — eight textures, eight CPU mip chains, and the earlier seven still
//! resident until the LRU reached them.

use riode_core::foundation::{Color, Point, ResolvedRect};
use riode_core::render::DamageRegion;
use riode_core::scene::command::SceneCommand;
use riode_core::scene::image::ImageSource;
use riode_core::scene::scene::Scene;
use riode_core::scene::SceneImage;
use riode_engine_wgpu::{ReadbackBuffer, WgpuContext, WgpuRenderer};

const WIDTH: u32 = 120;
const HEIGHT: u32 = 90;

fn full_damage() -> DamageRegion {
    let mut damage = DamageRegion::new();
    damage.push(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(WIDTH as f32)
            .height(HEIGHT as f32)
            .build(),
    );
    damage
}

/// One scene drawing `handle` over a 60 × 60 box at the surface's corner.
fn scene(handle: &SceneImage) -> Scene {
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
    chunk.push(SceneCommand::DrawSceneImage {
        rect: ResolvedRect::builder()
            .x(10.0)
            .y(10.0)
            .width(60.0)
            .height(60.0)
            .build(),
        image: handle.clone(),
        tint: Color::WHITE,
        cut: None,
    });
    scene.push_chunk(chunk);
    scene
}

/// A `size` × `size` frame of one opaque colour.
fn frame(size: u32, rgb: [u8; 3]) -> ImageSource {
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for _ in 0..size * size {
        pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    ImageSource::from_rgba8(size, size, pixels)
}

fn renderer() -> (WgpuRenderer, ReadbackBuffer) {
    let gpu = pollster::block_on(WgpuContext::headless(
        riode_engine_wgpu::Extent::new(WIDTH, HEIGHT),
        riode_engine_wgpu::RenderOptions::default(),
    ))
    .expect("headless WGPU context");
    (WgpuRenderer::new(gpu), ReadbackBuffer::new())
}

#[test]
fn eight_frames_are_one_texture_and_the_last_frame_is_drawn() {
    let (mut renderer, mut readback) = renderer();
    let handle = SceneImage::new();
    handle.write(frame(16, [255, 0, 0]));

    // The first frame allocates the texture; compare against a renderer that has drawn nothing yet.
    let before = renderer.gpu_memory_report().texture_objects;
    let damage = full_damage();
    // A fresh scene per frame, because that is what the tree emits: a chunk is rebuilt from the node's
    // commands every frame, and the handle's generation is part of the chunk's content hash.
    renderer
        .render_scene_offscreen(&scene(&handle), Color::hex(0x000000), &damage)
        .expect("render");
    let after_first = renderer.gpu_memory_report().texture_objects;
    assert_eq!(
        after_first,
        before + 1,
        "the first frame must create exactly one texture"
    );

    // Seven more frames, each a different colour, each painted. The last is pure green so the
    // assertion is "the newest frame is on screen" rather than a claim about the transfer curve.
    for step in 1..8u8 {
        let colour = if step == 7 {
            [0, 255, 0]
        } else {
            [255, step * 30, 0]
        };
        handle.write(frame(16, colour));
        renderer
            .render_scene_offscreen(&scene(&handle), Color::hex(0x000000), &damage)
            .expect("render");
    }
    assert_eq!(
        renderer.gpu_memory_report().texture_objects,
        after_first,
        "seven more frames must not allocate a second texture"
    );

    // And the pixels on screen are the last frame written, not the first.
    let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");
    let at = (40 * WIDTH as usize + 40) * 4;
    let seen = &pixels[at..at + 4];
    assert!(
        seen[1] > 200 && seen[0] < 60,
        "the quad must show the newest frame (green), not the one the texture was created with: {seen:?}"
    );
}

/// A frame that has not changed is not uploaded again: the generation check is what makes a still
/// handle free. The measurement is the upload counter, since the texture count cannot see a redundant
/// `write_texture`.
#[test]
fn the_same_frame_is_not_uploaded_twice() {
    let (mut renderer, _readback) = renderer();
    let handle = SceneImage::new();
    handle.write(frame(8, [0, 255, 0]));
    let damage = full_damage();

    let first = renderer
        .render_scene_offscreen_counted(&scene(&handle), Color::hex(0x000000), &damage)
        .expect("render");
    // The same frame, drawn again: same generation, so the same content hash and the same chunk.
    let second = renderer
        .render_scene_offscreen_counted(&scene(&handle), Color::hex(0x000000), &damage)
        .expect("render");
    assert_eq!(
        second.images_uploaded,
        Some(0),
        "a frame already on the GPU must not be uploaded again (the first pass uploaded {:?})",
        first.images_uploaded
    );

    // A new frame does upload — the check is a generation, not a latch.
    handle.write(frame(8, [0, 0, 255]));
    let third = renderer
        .render_scene_offscreen_counted(&scene(&handle), Color::hex(0x000000), &damage)
        .expect("render");
    assert_eq!(third.images_uploaded, Some(1), "one new frame, one upload");
}
