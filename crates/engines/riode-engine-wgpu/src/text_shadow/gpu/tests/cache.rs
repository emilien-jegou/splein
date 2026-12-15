// Responsibility: Tests text-shadow cache hits and stale-entry pruning.

use super::*;

#[test]
fn the_cache_reuses_a_hit_and_prunes_stale_entries() {
    pollster::block_on(async {
        let gpu = WgpuContext::init_headless(64, 64)
            .await
            .expect("headless context");
        let (atlas, verts, segments, target) = atlas_with_square(&gpu);
        let pipes = ShadowPipelines::new(&gpu.device);
        let (w, h) = (target.width.round() as u32, target.height.round() as u32);
        let layer = GlyphShadowLayer {
            dx: 0.0,
            dy: 0.0,
            sigma: 2.0,
            spread: 0.0,
            opacity: 1.0,
        };
        let tex = pipes
            .render(
                &gpu.device,
                &gpu.queue,
                &verts,
                &segments,
                &atlas,
                target,
                (w, h),
                &layer,
                1.0,
                &Color::BLACK,
            )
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
        assert!(
            Arc::ptr_eq(&image, &hit),
            "same texture reused, not re-rendered"
        );
        // Prune window: an entry untouched past the window drops.
        stage.begin_frame(2);
        assert!(stage.hit(9, 2).is_some(), "within the window");
        drop(stage.hit(9, 2));
        stage.begin_frame(3 + 4);
        assert!(stage.hit(9, 7).is_none(), "stale entry pruned");
        let _ = cache_key(0, &Color::BLACK, &layer, 1.0);
    });
}
