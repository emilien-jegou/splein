// Diagnostic probe (roadmap-2) — the RASTER half, by itself.
//
// Builds scenes from core's SceneCommand IR by hand (NO elements import:
// the raster crate's contract is scene IR only). Per frame it drives the
// real wgpu path exactly as WgpuBackend::present does — scroll-shift blits
// on the persistent canvas, then render_scene_offscreen (base wipe + chunk
// culling + emit + atlas flush) — then reads the canvas back and reports
// per-row ink. Scene content mimics what the compiler emits for a scrolled
// list: page-background chunk; one chunk per row in the window with
// clip-intersected bounds and the viewport as the inherited clip.
//
// Purpose: reproduce and localize the user's "rows show for a split second
// then disappear; most of the time empty" on the real software rasterizer.

use riode_core::foundation::{Color, Point, ResolvedRect};
use riode_core::render::{DamageRegion, ScrollShift};
use riode_core::scene::chunk::{InheritedClip, InheritedClips};
use riode_core::scene::command::SceneCommand;
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::ReadbackBuffer;
use riode_engine_wgpu::WgpuContext;
use riode_engine_wgpu::WgpuRenderer;
use riode_primitives::Fill;

const W: u32 = 960;
const H: u32 = 540;
const ROWS: usize = 24;
const ROW_H: f32 = 48.0;
const VIEW_H: f32 = 110.0;

const PAGE: u32 = 0xF4F5F7;
const ROW_BG_A: u32 = 0xEDEFF3;
const ROW_BG_B: u32 = 0xE2E5EC;

fn bg_for(row: usize) -> Color {
    Color::hex(if row.is_multiple_of(2) { ROW_BG_A } else { ROW_BG_B })
}

/// Builds the scene for one frame at scroll offset `s`, mirroring the
/// compiler's chunking shape (page bg; per-row chunks with clip-intersected
/// bounds and the viewport inherited clip; placement identity; fresh).
fn build_scene(offset: f32, rows: std::ops::Range<usize>) -> Scene {
    let mut scene = Scene::new();

    let mut page = scene.new_chunk(ResolvedRect::new(0.0, 0.0, W as f32, H as f32), Point::ZERO);
    page.push(SceneCommand::DrawSurface {
        rect: ResolvedRect::new(0.0, 0.0, W as f32, H as f32),
        extent: ResolvedRect::new(0.0, 0.0, W as f32, H as f32),
        paint: riode_core::foundation::LayerPaint {
            surface: Some(Fill::solid(PAGE).into()),
            ..Default::default()
        },
    });
    scene.push_chunk(page);

    let mut clips = InheritedClips::new();
    clips.push(InheritedClip {
        rect: ResolvedRect::new(0.0, 0.0, W as f32, VIEW_H),
    });

    for i in rows {
        let y = i as f32 * ROW_H - offset;
        let bounds = ResolvedRect::new(0.0, y, W as f32, ROW_H)
            .intersect(&ResolvedRect::new(0.0, 0.0, W as f32, VIEW_H));
        let mut row = scene.new_chunk(bounds, Point::new(0.0, y));
        row.inherited_clips = clips.clone();
        row.push(SceneCommand::DrawSurface {
            rect: ResolvedRect::new(0.0, 0.0, W as f32, ROW_H),
            extent: ResolvedRect::new(0.0, 0.0, W as f32, ROW_H),
            paint: riode_core::foundation::LayerPaint {
                surface: Some(Fill::solid(bg_for(i)).into()),
                ..Default::default()
            },
        });
        scene.push_chunk(row);
    }
    scene
}

/// Verbatim replica of WgpuBackend::apply_scroll_shifts (backend.rs:34-88)
/// operating on the persistent canvas.
fn shift_frame(renderer: &mut WgpuRenderer, shift: ScrollShift) {
    let gpu = &renderer.gpu();
    let scale = renderer.scale();
    let sw = gpu.config().width as i32;
    let sh = gpu.config().height as i32;
    let dx = (shift.delta.x * scale).round() as i32;
    let dy = (shift.delta.y * scale).round() as i32;
    let clip_x = (shift.clip.x * scale).round() as i32;
    let clip_y = (shift.clip.y * scale).round() as i32;
    let clip_w = (shift.clip.width * scale).round() as i32;
    let clip_h = (shift.clip.height * scale).round() as i32;
    let (src_x, dst_x, copy_w) = if dx >= 0 {
        (clip_x, clip_x + dx, clip_w - dx)
    } else {
        (clip_x - dx, clip_x, clip_w + dx)
    };
    let (src_y, dst_y, copy_h) = if dy >= 0 {
        (clip_y, clip_y + dy, clip_h - dy)
    } else {
        (clip_y - dy, clip_y, clip_h + dy)
    };
    if copy_w > 0
        && copy_h > 0
        && src_x >= 0
        && src_y >= 0
        && src_x + copy_w <= sw
        && src_y + copy_h <= sh
        && dst_x >= 0
        && dst_y >= 0
        && dst_x + copy_w <= sw
        && dst_y + copy_h <= sh
    {
        let mut enc = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("probe-shift"),
            });
        // The shift ping-pongs through a scratch texture, as the engine's `copy_scroll` does:
        // wgpu 30 rejects copying a subresource onto itself, and a same-texture shift is that.
        let scratch = gpu.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("probe-shift-scratch"),
            size: wgpu::Extent3d { width: sw as u32, height: sh as u32, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: gpu.persistent().format(),
            usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let extent = wgpu::Extent3d { width: copy_w as u32, height: copy_h as u32, depth_or_array_layers: 1 };
        enc.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: gpu.persistent(),
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: src_x as u32,
                    y: src_y as u32,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: &scratch,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            extent,
        );
        enc.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &scratch,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: gpu.persistent(),
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: dst_x as u32,
                    y: dst_y as u32,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            extent,
        );
        gpu.queue().submit(Some(enc.finish()));
    }
}

/// The raster-level "is this row painted" verdict for one row's on-screen band.
///
/// `1.0` when any pixel in the band differs from the page color, `0.0` when none does, and `-1.0`
/// when the band falls entirely outside the frame — three states, because "not on screen" and
/// "on screen and blank" are different failures and a two-valued answer would conflate them.
fn row_inked(pixels: &[u8], offset: f32, row: usize, base: [u8; 3]) -> f32 {
    let top_device = ((row as f32 * ROW_H - offset).round() as i32).clamp(0, H as i32);
    let bottom_device = ((row as f32 * ROW_H - offset + ROW_H).round() as i32).clamp(0, H as i32);
    let (y0, y1) = (top_device as usize, bottom_device as usize);
    if y1 <= y0 {
        return -1.0;
    }
    for y in y0..y1 {
        for x in 0..W as usize {
            let p = (y * W as usize + x) * 4;
            let diff = pixels[p].abs_diff(base[0]) as u32
                + pixels[p + 1].abs_diff(base[1]) as u32
                + pixels[p + 2].abs_diff(base[2]) as u32;
            if diff > 12 {
                return 1.0; // some pixels differ from base
            }
        }
    }
    0.0
}

fn base_bytes(c: Color) -> [u8; 3] {
    [
        (c.r * 255.0) as u8,
        (c.g * 255.0) as u8,
        (c.b * 255.0) as u8,
    ]
}

#[test]
fn virtual_raster_rows_vanish() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(W, H)
            .await
            .expect("headless gpu");
        let mut renderer = WgpuRenderer::new(gpu);
        renderer.set_scale(1.0);

        let base = Color::hex(PAGE);
        let base_rgb = base_bytes(base);
        let mut readback = ReadbackBuffer::new();
        let mut offset = 0.0f32;

        // Warm-up frame: full clear (the very first present is always full).
        let scene = build_scene(0.0, 0..ROWS);
        let mut full = DamageRegion::new();
        full.push(ResolvedRect::new(0.0, 0.0, W as f32, H as f32));
        renderer
            .render_scene_offscreen(&scene, base, &full)
            .expect("render");
        let _ = readback.readback_rgba8(renderer.gpu()).expect("readback");

        // Wheel cadence from the measured wheel probe: +80px per frame; the
        // window rebuilds on laid frames (~every 3rd), the others walk the
        // strip + shift fast path.
        for step in 0..12 {
            offset += 80.0;
            let laid = step % 3 == 0;
            let s = offset;
            let first = ((s / ROW_H).floor() as usize).saturating_sub(15);
            let last = (first + 19).min(ROWS);
            let scene = build_scene(s, first..last);

            let mut frame_damage = DamageRegion::new();
            if laid {
                // Measured wipe shape: spans old margins to new margins,
                // unclipped to the viewport.
                frame_damage.push(ResolvedRect::new(
                    -1.0,
                    -s - 81.0,
                    962.0,
                    ROWS as f32 * ROW_H + 82.0,
                ));
            } else {
                let d = 80.0;
                frame_damage.push_scroll_shift(
                    ResolvedRect::new(0.0, 0.0, W as f32, VIEW_H),
                    Point::new(0.0, -d),
                );
                frame_damage.push(ResolvedRect::new(
                    0.0,
                    VIEW_H - d - 1.0 + (-1.0),
                    W as f32,
                    d + 1.0,
                ));
            }
            let mut cull = DamageRegion::new();
            for r in frame_damage.rects() {
                cull.push(*r);
            }
            let shifts: Vec<_> = frame_damage.scroll_shifts().to_vec();
            for shift in shifts {
                shift_frame(&mut renderer, shift);
            }

            renderer
                .render_scene_offscreen(&scene, base, &cull)
                .expect("render");
            let pixels = readback.readback_rgba8(renderer.gpu()).expect("readback");

            let mut line = format!(
                "step={step:>2} off={s:>6.0} laid={laid} chunks={}",
                scene.len()
            );
            for row in 0..ROWS {
                let r = row_inked(&pixels, s, row, base_rgb);
                if r >= 0.0 {
                    line.push_str(&format!(" r{row}:{r}"));
                }
            }
            println!("{line}");
        }
    });
}
