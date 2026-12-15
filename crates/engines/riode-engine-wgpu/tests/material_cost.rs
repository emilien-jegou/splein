// Responsibility: What one material signature costs — composing its chain, versus compiling its pipeline.
//
// `roadmap/architecture.md`'s precompiled-material item and a runtime-composition optimisation are
// competing answers to "a material's first use is expensive". This measures both halves so the
// comparison is in one unit: µs per signature for composing a chain into WGSL, and µs (or ms) per
// signature for turning that WGSL into a pipeline.
//
// The two are cached differently, which matters for the reading: a composition is cached in-process
// per `(phase, signature)`, a pipeline is cached in-process *and* on disk across runs. So the
// composition cost is paid once per process per signature, and the pipeline cost once per signature
// per cold cache.

use std::time::Instant;

use riode_core::foundation::ResolvedRect;
use riode_core::foundation::{Chain, LayerPaint};
use riode_core::render::DamageRegion;
use riode_core::scene::scene::Scene;
use riode_core::scene::SceneCommand;
use riode_engine_wgpu::compose::{compose_group, Fusion, GroupPhase};
use riode_primitives::Fill;

mod common;

use common::{paint_counted, renderer_at, renderer_with};

const WIDTH: u32 = 256;
const HEIGHT: u32 = 192;

/// A `surface` chain of `passes` fills — the composition shape without needing a primitive's
/// parameters: what the composer does with a chain does not depend on which stages it chains.
fn paint(passes: usize) -> LayerPaint {
    let chain: Chain = (0..passes).fold(Chain::empty(), |chain, _| {
        chain.with_pass(Fill::solid(0x101014))
    });
    LayerPaint {
        surface: Some(chain),
        ..LayerPaint::default()
    }
}

fn scene_of(paint: &LayerPaint) -> Scene {
    let mut scene = Scene::new();
    let bounds = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(WIDTH as f32)
        .height(HEIGHT as f32)
        .build();
    let mut chunk = scene.new_chunk(bounds, riode_core::foundation::Point::ZERO);
    chunk.push(SceneCommand::DrawSurface {
        rect: bounds,
        extent: bounds,
        paint: paint.clone(),
    });
    scene.push_chunk(chunk);
    scene
}

fn full() -> DamageRegion {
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

/// Composing a chain into WGSL: pure CPU, no device.
#[test]
fn what_composing_a_chain_costs() {
    for passes in [1usize, 3, 6] {
        let paint = paint(passes);
        // Warm the allocator, then time enough calls for a stable per-call figure.
        let _ = compose_group()
            .paint(&paint)
            .phase(GroupPhase::Surface)
            .group(0)
            .fusion(Fusion::Fused)
            .call();
        let runs = 200;
        let started = Instant::now();
        let mut bytes = 0usize;
        for _ in 0..runs {
            let composed = compose_group()
                .paint(&paint)
                .phase(GroupPhase::Surface)
                .group(0)
                .fusion(Fusion::Fused)
                .call();
            bytes += composed.wgsl.len();
        }
        let per_call = started.elapsed().as_nanos() / runs as u128;
        println!(
            "compose: {passes} passes -> {per_call} ns/composition ({} B of WGSL, {} groups)",
            bytes / runs,
            riode_engine_wgpu::compose::group_count(&paint, GroupPhase::Surface, Fusion::Fused),
        );
    }
}

/// Is the compile a per-signature cost or a one-time one? Three arms, one renderer each, with
/// 1, 2 and 4 *distinct* chains (1, 2 and 4 passes — a different pass count is a different
/// composition, hence a different signature) drawn in one frame.
#[test]
fn whether_the_hitch_is_per_signature() {
    riode_core::runtime::set_renderer_timing_enabled(true);
    riode_engine_wgpu::set_encode_census_enabled(true);
    for signatures in [1usize, 2, 4] {
        let (mut renderer, _readback) = renderer_at(WIDTH, HEIGHT);
        let scene = scene_of_many(signatures);
        let first = paint_counted(&mut renderer, &scene, &full());
        let second = paint_counted(&mut renderer, &scene, &full());
        let (a, b) = (
            first.encode_submit_cpu_ns.unwrap_or(0),
            second.encode_submit_cpu_ns.unwrap_or(0),
        );
        println!(
            "signatures: {signatures} -> identify {} µs then {} µs, delta {} µs for {} compositions ({} µs of it composing)",
            a / 1000,
            b / 1000,
            (a.saturating_sub(b)) / 1000,
            first.compositions.unwrap_or(0),
            first.compose_cpu_ns.unwrap_or(0) / 1000,
        );
    }
}

/// A scene drawing `count` boxes, each with a chain of `1..=count` passes.
fn scene_of_many(count: usize) -> Scene {
    use riode_core::foundation::{Chain, Point};
    let mut scene = Scene::new();
    for index in 0..count {
        let passes = index + 1;
        let chain: Chain = (0..passes).fold(Chain::empty(), |chain, _| {
            chain.with_pass(Fill::solid(0x101014))
        });
        let paint = LayerPaint {
            surface: Some(chain),
            ..LayerPaint::default()
        };
        let x = 8.0 + index as f32 * 40.0;
        let rect = ResolvedRect::builder()
            .x(x)
            .y(8.0)
            .width(32.0)
            .height(32.0)
            .build();
        let mut chunk = scene.new_chunk(
            ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(WIDTH as f32)
                .height(HEIGHT as f32)
                .build(),
            Point::ZERO,
        );
        chunk.push(SceneCommand::DrawSurface {
            rect,
            extent: rect,
            paint,
        });
        scene.push_chunk(chunk);
    }
    scene
}

/// Compiling a pipeline: the frame that first uses a material, against the frame that reuses it.
#[test]
fn what_compiling_a_pipeline_costs() {
    riode_core::runtime::set_renderer_timing_enabled(true);
    riode_engine_wgpu::set_encode_census_enabled(true);
    for passes in [1usize, 3] {
        let paint = paint(passes);
        let (mut renderer, _readback) = renderer_at(WIDTH, HEIGHT);
        let scene = scene_of(&paint);
        let first = paint_counted(&mut renderer, &scene, &full());
        let second = paint_counted(&mut renderer, &scene, &full());
        let (a, b) = (
            first.encode_submit_cpu_ns.unwrap_or(0),
            second.encode_submit_cpu_ns.unwrap_or(0),
        );
        println!(
            "compile: {passes} passes -> encode+submit {} µs then {} µs (delta {} µs); compositions {} then {}; compose_cpu {} µs then {} µs",
            a / 1000,
            b / 1000,
            (a.saturating_sub(b)) / 1000,
            first.compositions.unwrap_or(0),
            second.compositions.unwrap_or(0),
            first.compose_cpu_ns.unwrap_or(0) / 1000,
            second.compose_cpu_ns.unwrap_or(0) / 1000,
        );
    }
}

/// Does the disk cache actually remove the compile? Two processes' worth of work: one writes the
/// cache, the next starts seeded from it. If the seed is honoured, the second process's first
/// frame should not pay the ~13 ms the cold one does.
#[test]
fn whether_a_seeded_cache_removes_the_compile() {
    use riode_engine_wgpu::{PipelineCache, RenderOptions};
    riode_core::runtime::set_renderer_timing_enabled(true);
    riode_engine_wgpu::set_encode_census_enabled(true);
    let dir = std::env::temp_dir().join(format!(
        "riode-material-cost-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default()
    ));
    let paint = paint(1);

    let cold = {
        let (mut renderer, _readback) = renderer_with(RenderOptions {
            pipeline_cache: PipelineCache::At(dir.clone()),
            ..RenderOptions::default()
        });
        let scene = scene_of(&paint);
        let first = paint_counted(&mut renderer, &scene, &full());
        let second = paint_counted(&mut renderer, &scene, &full());
        let seeded = renderer.gpu().pipeline_cache_seeded_bytes();
        (
            first.encode_submit_cpu_ns.unwrap_or(0) / 1000,
            second.encode_submit_cpu_ns.unwrap_or(0) / 1000,
            seeded,
        )
    };

    let warm = {
        let (mut renderer, _readback) = renderer_with(RenderOptions {
            pipeline_cache: PipelineCache::At(dir.clone()),
            ..RenderOptions::default()
        });
        let scene = scene_of(&paint);
        let first = paint_counted(&mut renderer, &scene, &full());
        let seeded = renderer.gpu().pipeline_cache_seeded_bytes();
        (first.encode_submit_cpu_ns.unwrap_or(0) / 1000, seeded)
    };

    let _ = std::fs::remove_dir_all(&dir);
    println!(
        "seeded: cold frame1 {} µs (seeded {:?}), cold frame2 {} µs; warm-start frame1 {} µs (seeded {:?})",
        cold.0, cold.2, cold.1, warm.0, warm.1
    );
}
