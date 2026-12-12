// Responsibility: Probes for the glyph atlas — page growth that does not move cells, and the refusal that keeps a full atlas from doing so.

use super::*;
use super::super::Ink;
use std::sync::Arc;

fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("test-glyph-layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::FRAGMENT,
                binding: 0,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::FRAGMENT,
                binding: 1,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

/// A coverage request with zero bearings: these probes are about page placement, not about where
/// the bitmap sits under a pen.
fn coverage<'a>(w: u32, h: u32, data: &'a [u8]) -> Coverage<'a> {
    Coverage {
        w,
        h,
        left: 0,
        top: 0,
        data,
        ink: Ink::Mask,
    }
}

#[test]
fn full_page_allocates_a_second_page_without_moving_page_zero() {
    pollster::block_on(async {
        let gpu = crate::context::WgpuContext::init_headless(64, 64)
            .await
            .expect("headless WGPU context");
        let linear = Arc::new(
            gpu.device
                .create_sampler(&wgpu::SamplerDescriptor::default()),
        );
        let nearest = Arc::new(
            gpu.device
                .create_sampler(&wgpu::SamplerDescriptor::default()),
        );
        let mut atlas =
            GlyphAtlas::new(
                &gpu.device,
                Arc::new(layout(&gpu.device)),
                linear,
                nearest,
                Arc::clone(gpu.meter()),
            );
        assert_eq!(atlas.pages.len(), 1);

        // 2040² + gutters nearly fills a 2048² page.
        let big = vec![255u8; 2040 * 2040];
        let first = atlas
            .insert(
                &gpu.device,
                &gpu.queue,
                SlotKey::new(GlyphKey(1), 0, 16),
                &coverage(2040, 2040, &big),
            )
            .expect("first page has room");
        assert_eq!(first.page, 0);

        let small = vec![255u8; 100 * 100];
        let second = atlas
            .insert(
                &gpu.device,
                &gpu.queue,
                SlotKey::new(GlyphKey(2), 0, 16),
                &coverage(100, 100, &small),
            )
            .expect("second page has room");
        assert_eq!(second.page, 1);
        assert_eq!(atlas.pages.len(), 2);

        // The first glyph keeps its page and UVs; the new page did not
        // repack or relocate it.
        let again = atlas.get(SlotKey::new(GlyphKey(1), 0, 16)).expect("still present");
        assert_eq!(again.page, 0);
        assert_eq!((again.u0, again.v0), (first.u0, first.v0));

        atlas.next_frame(&gpu.queue);
        atlas.touch((1, 2, 0, 16));
        atlas.flush(&gpu.queue);
    });
}

/// A frame that fills the atlas must not move what it has already baked.
///
/// Every glyph inserted before the refusal has UVs in vertices this frame already emitted, and
/// a repack relocates every surviving cell. So a glyph that finds all pages full is refused, and
/// the repack it needs is owed to the next frame — which pays it before baking anything, bumping
/// the generation, which is what makes every chunk re-emit against the new layout.
#[test]
fn a_full_atlas_refuses_a_glyph_instead_of_moving_the_ones_already_baked() {
    pollster::block_on(async {
        let gpu = crate::context::WgpuContext::init_headless(64, 64)
            .await
            .expect("headless WGPU context");
        let mut atlas = GlyphAtlas::new(
            &gpu.device,
            Arc::new(layout(&gpu.device)),
            Arc::new(gpu.device.create_sampler(&wgpu::SamplerDescriptor::default())),
            Arc::new(gpu.device.create_sampler(&wgpu::SamplerDescriptor::default())),
            Arc::clone(gpu.meter()),
        );

        // 2040² plus gutters nearly fills a 2048² page: one glyph per page, until the atlas is
        // at its page limit.
        let big = vec![255u8; 2040 * 2040];
        let mut baked = Vec::new();
        for i in 0..MAX_PAGES as u64 {
            let entry = atlas
                .insert(
                    &gpu.device,
                    &gpu.queue,
                    SlotKey::new(GlyphKey(100 + i), 0, 16),
                    &coverage(2040, 2040, &big),
                )
                .expect("a page still has room");
            baked.push(entry);
        }
        assert_eq!(atlas.pages.len(), MAX_PAGES);
        let generation = atlas.generation();

        let small = vec![255u8; 100 * 100];
        let refused = atlas.insert(
            &gpu.device,
            &gpu.queue,
            SlotKey::new(GlyphKey(7), 0, 16),
            &coverage(100, 100, &small),
        );
        assert!(
            refused.is_none(),
            "a full atlas refuses the glyph rather than relocating a page in use"
        );
        assert_eq!(
            atlas.generation(),
            generation,
            "nothing moved, so UVs baked earlier this frame still address their coverage"
        );
        assert_eq!(atlas.refused(), 1, "the refusal is counted, not silent");
        for (i, entry) in baked.iter().enumerate() {
            let again = atlas
                .get(SlotKey::new(GlyphKey(100 + i as u64), 0, 16))
                .expect("still resident");
            assert_eq!(
                (again.page, again.u0, again.v0),
                (entry.page, entry.u0, entry.v0),
                "an earlier glyph moved under a frame that had already drawn it"
            );
        }

        // The debt is paid between frames, and paying it is what invalidates every replay.
        atlas.next_frame(&gpu.queue);
        assert_ne!(
            atlas.generation(),
            generation,
            "the owed repack did not land, or it landed without invalidating replays"
        );

        // Nothing was stale, so the repack reclaimed nothing: the working set does not fit, and
        // further refusals must not schedule repacks that cannot help.
        let saturated = atlas.generation();
        assert!(
            atlas
                .insert(
                    &gpu.device,
                    &gpu.queue,
                    SlotKey::new(GlyphKey(8), 0, 16),
                    &coverage(100, 100, &small),
                )
                .is_none()
        );
        atlas.next_frame(&gpu.queue);
        atlas.next_frame(&gpu.queue);
        assert_eq!(
            atlas.generation(),
            saturated,
            "a saturated atlas repacked again for no space"
        );

        // A bitmap larger than an empty page never fits: refused, counted, and no page churn.
        assert!(
            atlas
                .insert(
                    &gpu.device,
                    &gpu.queue,
                    SlotKey::new(GlyphKey(9), 0, 16),
                    &coverage(4096, 4096, &small),
                )
                .is_none(),
            "an oversized bitmap has no residency, and no growth will give it one"
        );
        assert_eq!(atlas.pages.len(), MAX_PAGES);
    });
}
