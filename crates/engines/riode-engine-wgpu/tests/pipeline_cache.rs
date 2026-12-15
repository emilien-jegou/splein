//! II.6's disk half: the cache a process writes is the cache the next one starts from.
//!
//! The claim under test is not "compilation got faster" — that needs a bench, and the bench row is
//! `EncodeCensus::compositions`. The claim here is the weaker one the bench depends on: a frame
//! renders the same pixels whether or not the process was seeded, and the seed is non-empty on the
//! second start. A cache that changed the image would be worse than no cache at all, and a cache
//! that never writes is a bench row reporting a saving that never happened.
//!
//! `PipelineCache::At(dir)` points the write-back at a directory this test owns: the developer's real
//! cache is not something a probe may read or overwrite, and stating the directory as a value means
//! the two arms of the comparison cannot see each other's environment reads.

mod common;

use common::{full_damage, paint, renderer_with};
use riode_core::foundation::{LayerPaint, Point, ResolvedRect};
use riode_core::scene::scene::Scene;
use riode_engine_wgpu::{PipelineCache, RenderOptions};
use riode_primitives::Fill;
use std::path::Path;

/// One process's worth of work: open a context, build the renderer (which compiles every base
/// pipeline), render one frame, read it back.
fn frame(dir: &Path) -> (Vec<u8>, Option<u64>, Option<std::path::PathBuf>) {
    let (mut renderer, mut readback) = renderer_with(RenderOptions {
        pipeline_cache: PipelineCache::At(dir.to_path_buf()),
        ..RenderOptions::default()
    });
    let mut scene = Scene::new();
    let mut chunk = scene.new_chunk(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(common::WIDTH as f32)
            .height(common::HEIGHT as f32)
            .build(),
        Point::ZERO,
    );
    chunk.push(riode_core::scene::command::SceneCommand::DrawSurface {
        rect: ResolvedRect::builder()
            .x(8.0)
            .y(8.0)
            .width(40.0)
            .height(24.0)
            .build(),
        extent: ResolvedRect::builder()
            .x(8.0)
            .y(8.0)
            .width(40.0)
            .height(24.0)
            .build(),
        paint: LayerPaint {
            surface: Some(Fill::solid(0x3366CC).into()),
            ..LayerPaint::default()
        },
    });
    scene.push_chunk(chunk);
    let pixels = paint(&mut renderer, &mut readback, &scene, &full_damage());
    let seeded = renderer.gpu().pipeline_cache_seeded_bytes();
    let path = renderer
        .gpu()
        .pipeline_cache_path()
        .map(|p| p.to_path_buf());
    (pixels, seeded, path)
}

#[test]
fn the_second_start_is_seeded_by_the_first_ones_write_back() {
    let dir = std::env::temp_dir().join(format!(
        "riode-pipeline-cache-{}-{}",
        std::process::id(),
        // One directory per run, so a stale file from an earlier run cannot seed the "cold" arm.
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default()
    ));
    let (cold_pixels, cold_seeded, path) = frame(&dir);
    let Some(path) = path else {
        // No `Features::PIPELINE_CACHE` on this backend: the disk half is disabled, and that is
        // the answer, not a zero. A zero would be indistinguishable from "compiled nothing".
        assert_eq!(cold_seeded, None, "disabled means None, never 0");
        return;
    };
    assert_eq!(cold_seeded, Some(0), "an empty directory seeds nothing");

    // The write-back is inside the render path, but it is debounced; ask explicitly so the
    // assertion does not depend on the frame having crossed the interval.
    let written = std::fs::read(&path)
        .unwrap_or_else(|e| panic!("the cache was not written back to {}: {e}", path.display()));
    assert!(!written.is_empty(), "the write-back produced an empty file");

    let (warm_pixels, warm_seeded, warm_path) = frame(&dir);
    assert_eq!(
        warm_path.as_deref(),
        Some(path.as_path()),
        "one file per adapter"
    );
    assert_eq!(
        warm_seeded,
        Some(written.len() as u64),
        "the second start is seeded with exactly what the first wrote"
    );
    assert_eq!(
        cold_pixels, warm_pixels,
        "a seeded cache must draw the same pixels as a cold one"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
