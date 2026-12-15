// Responsibility: Tests virtualized row rasterization and readback.

use super::*;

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
        full.push(
            ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(W as f32)
                .height(H as f32)
                .build(),
        );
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
                frame_damage.push(
                    ResolvedRect::builder()
                        .x(-1.0)
                        .y(-s - 81.0)
                        .width(962.0)
                        .height(ROWS as f32 * ROW_H + 82.0)
                        .build(),
                );
            } else {
                let d = 80.0;
                frame_damage.push_scroll_shift(
                    ResolvedRect::builder()
                        .x(0.0)
                        .y(0.0)
                        .width(W as f32)
                        .height(VIEW_H)
                        .build(),
                    Point::new(0.0, -d),
                );
                frame_damage.push(
                    ResolvedRect::builder()
                        .x(0.0)
                        .y(VIEW_H - d - 1.0 + (-1.0))
                        .width(W as f32)
                        .height(d + 1.0)
                        .build(),
                );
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
