// Responsibility: Headless GPU checks for the text-shadow blur stage's
// offscreen render — blur shape, spread dilate, premultiplied tint.

use std::sync::Arc;

use super::ShadowPipelines;
use super::super::super::command::RunSegment;
use super::super::super::context::WgpuContext;
use super::super::super::glyph::atlas::{Coverage, GlyphAtlas, SlotKey};
use super::super::super::glyph::raster::GlyphKey;
use super::super::super::glyph::Ink;
use super::super::super::pipeline::GlyphVertex;
use super::super::cache::TextShadowStage;
use super::super::cache_key;
use riode_core::foundation::{Color, ResolvedRect};
use riode_core::scene::glyph_shadow::GlyphShadowLayer;

/// Reads an RGBA8 texture back headlessly (one mip, padded rows).
fn readback(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    w: u32,
    h: u32,
) -> Vec<u8> {
    let bytes_per_row = (w * 4).div_ceil(256) * 256;
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test-shadow-readback"),
        size: (bytes_per_row * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    queue.submit([enc.finish()]);
    let slice = buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        drop(tx.send(r));
    });
    device
        .poll(wgpu::PollType::Wait { submission_index: None, timeout: None })
        .expect("device poll");
    rx.recv().expect("map result").expect("map ok");
    let data = slice.get_mapped_range().expect("mapped").to_vec();
    buf.unmap();
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let row = &data[(y * bytes_per_row) as usize..][..(w * 4) as usize];
        out.extend_from_slice(row);
    }
    out
}

fn coverage_vert(x: f32, y: f32, u: f32, v: f32) -> GlyphVertex {
    GlyphVertex { pos: [x, y], uv: [u, v], color: [1.0; 4] }
}

/// An atlas with one solid 24x24 coverage cell; the quad replays that cell
/// 1:1 into a target padded 8 px around it.
fn atlas_with_square(
    gpu: &WgpuContext,
) -> (GlyphAtlas, Vec<GlyphVertex>, Vec<RunSegment>, ResolvedRect) {
    let linear = Arc::new(gpu.device.create_sampler(&wgpu::SamplerDescriptor::default()));
    let nearest = Arc::new(gpu.device.create_sampler(&wgpu::SamplerDescriptor::default()));
    let layout = Arc::new(crate::pipeline::glyph_bind_layout(&gpu.device));
    let mut atlas = GlyphAtlas::new(
        &gpu.device,
        layout,
        linear,
        nearest,
        Arc::clone(gpu.meter()),
    );
    let side = 24u32;
    let cell = vec![255u8; (side * side) as usize];
    let entry = atlas
        .insert(
            &gpu.device,
            &gpu.queue,
            SlotKey::new(GlyphKey(7), 0, 16),
            &Coverage {
                w: side,
                h: side,
                left: 0,
                top: 0,
                data: &cell,
                ink: Ink::Mask,
            },
        )
        .expect("atlas insert");
    atlas.flush(&gpu.queue);
    let page_px = 2048.0f32;
    let (x0, y0) = (entry.u0 * page_px, entry.v0 * page_px);
    let verts = vec![
        coverage_vert(x0, y0, entry.u0, entry.v0),
        coverage_vert(x0 + side as f32, y0, entry.u1, entry.v0),
        coverage_vert(x0, y0 + side as f32, entry.u0, entry.v1),
        coverage_vert(x0 + side as f32, y0, entry.u1, entry.v0),
        coverage_vert(x0 + side as f32, y0 + side as f32, entry.u1, entry.v1),
        coverage_vert(x0, y0 + side as f32, entry.u0, entry.v1),
    ];
    let segments = vec![RunSegment { vert_start: 0, vert_count: 6, page: entry.page }];
    let target = ResolvedRect::new(x0 - 8.0, y0 - 8.0, side as f32 + 16.0, side as f32 + 16.0);
    (atlas, verts, segments, target)
}

#[test]
fn the_blur_stage_blurs_and_premultiplies_headlessly() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(64, 64).await.expect("headless context");
        let (atlas, verts, segments, target) = atlas_with_square(&gpu);
        let pipes = ShadowPipelines::new(&gpu.device);
        let (w, h) = (target.width.round() as u32, target.height.round() as u32);
        // The sharp run's ink centre, in target-local texels (ink 8..32).
        let (cx, cy) = (20usize, 20usize);
        let layer = GlyphShadowLayer { dx: 0.0, dy: 0.0, sigma: 2.0, spread: 0.0, opacity: 1.0 };
        let tex = pipes
            .render(&gpu.device, &gpu.queue, &verts, &segments, &atlas, target, (w, h),
                    &layer, 1.0, &Color::BLACK)
            .expect("blur render");
        let px = readback(&gpu.device, &gpu.queue, &tex, w, h);
        let alpha = |x: usize, y: usize| px[(y * w as usize + x) * 4 + 3];
        // Interior of a 24 px square under a sigma-2 blur stays opaque.
        assert_eq!(alpha(cx, cy), 255, "solid interior");
        let inside = alpha(10, cy); // 2 px inside the edge
        let skirt = alpha(6, cy); // 2 px outside the edge
        let far = alpha(1, 1); // 7 px outside: 3.5 sigma
        assert!(inside > 100 && inside < 255, "falloff inside the edge: {inside}");
        assert!(skirt > 0 && skirt < inside, "soft skirt decays outward: {skirt} < {inside}");
        assert!(far <= 2, "no coverage far from the ink: {far}");

        // Premultiply: a red shadow stores rgb = tint · coverage, so at
        // every texel the red channel equals the alpha channel.
        let tex = pipes
            .render(&gpu.device, &gpu.queue, &verts, &segments, &atlas, target, (w, h),
                    &layer, 1.0, &Color::rgb(1.0, 0.0, 0.0))
            .expect("tinted render");
        let px = readback(&gpu.device, &gpu.queue, &tex, w, h);
        for (i, chunk) in px.chunks(4).enumerate() {
            assert_eq!(chunk[0], chunk[3], "premultiplied at texel {i}");
            assert_eq!(chunk[1], 0, "green untouched by a red tint");
        }
    });
}

#[test]
fn spread_dilates_before_the_blur() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(64, 64).await.expect("headless context");
        let (atlas, verts, segments, target) = atlas_with_square(&gpu);
        let pipes = ShadowPipelines::new(&gpu.device);
        let (w, h) = (target.width.round() as u32, target.height.round() as u32);
        let layer = GlyphShadowLayer { dx: 0.0, dy: 0.0, sigma: 0.0, spread: 2.0, opacity: 1.0 };
        let tex = pipes
            .render(&gpu.device, &gpu.queue, &verts, &segments, &atlas, target, (w, h),
                    &layer, 1.0, &Color::BLACK)
            .expect("dilate render");
        let px = readback(&gpu.device, &gpu.queue, &tex, w, h);
        let alpha = |x: usize, y: usize| px[(y * w as usize + x) * 4 + 3];
        // A 2 px square dilation hardens the edges: no soft skirt — 1 px
        // outside the ink is fully covered, 4 px outside is not.
        assert_eq!(alpha(7, 20), 255, "dilated 1 px past the ink edge");
        assert!(alpha(3, 20) <= 2, "beyond the spread the coverage is gone");
        assert_eq!(alpha(20, 20), 255, "interior solid");
    });
}

#[test]
fn the_cache_reuses_a_hit_and_prunes_stale_entries() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(64, 64).await.expect("headless context");
        let (atlas, verts, segments, target) = atlas_with_square(&gpu);
        let pipes = ShadowPipelines::new(&gpu.device);
        let (w, h) = (target.width.round() as u32, target.height.round() as u32);
        let layer = GlyphShadowLayer { dx: 0.0, dy: 0.0, sigma: 2.0, spread: 0.0, opacity: 1.0 };
        let tex = pipes
            .render(&gpu.device, &gpu.queue, &verts, &segments, &atlas, target, (w, h),
                    &layer, 1.0, &Color::BLACK)
            .expect("blur render");
        let image = crate::text_shadow::gpu::render::adopt_rendered(
            gpu.meter(),
            &gpu.device,
            crate::text_shadow::RenderedTexture {
                texture: tex,
                w,
                h,
                key: 1,
            },
        );
        let mut stage = TextShadowStage::new();
        assert!(stage.hit(9, 0).is_none(), "miss before insert");
        stage.insert(9, image.clone(), 1);
        let hit = stage.hit(9, 2).expect("hit");
        assert!(Arc::ptr_eq(&image, &hit), "same texture reused, not re-rendered");
        // Prune window: an entry untouched past the window drops.
        stage.begin_frame(2);
        assert!(stage.hit(9, 2).is_some(), "within the window");
        drop(stage.hit(9, 2));
        stage.begin_frame(3 + 4);
        assert!(stage.hit(9, 7).is_none(), "stale entry pruned");
        let _ = cache_key(0, &Color::BLACK, &layer, 1.0);
    });
}
