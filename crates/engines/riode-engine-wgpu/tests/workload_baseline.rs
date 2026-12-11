//! The baseline the next workstream is judged against.
//!
//! Everything in Part II after verification is supposed to make a frame cheaper, and the two
//! regressions this project has already paid for came from guessing which part was expensive. This
//! file therefore does not assert a budget — it renders a representative scene, collects the counters
//! the renderer already reports, and prints them. Run it twice, once plain and once with
//! `RIODE_REFERENCE=1`, and the difference is the price of every reuse decision the engine makes.
//!
//! The scene is deliberately desktop-overlay-shaped rather than synthetic: a base, a dozen frosted
//! frosted cards (each one a capture plus a chain), a shadow under each card,
//! and a marker that moves every frame so damage is partial.
//!
//! Read the numbers as: `scene_build` is CPU spent turning chunks into batches and vertices,
//! `upload` is CPU spent staging those vertices, `encode+submit` is CPU spent recording the frame up
//! to `queue.submit`. That last one includes whatever the driver does synchronously on submit — it is
//! not a pure CPU number.
//!
//! The `  in ...` lines come from the encode census and are the reason this file exists: they split
//! `encode+submit` into the phases that own it, so a regression can be attributed instead of guessed
//! at. The census is diagnostic only — it is enabled here, and stays off unless a caller turns it on.
//!
//! Two dials, both from the environment: `RIODE_REFERENCE=1` renders the same workload with every
//! reuse switched off, and `RIODE_BENCH_CARDS=n` changes the number of cards so the per-card
//! slope can be separated from the fixed cost.

mod common;
#[path = "workload/report.rs"]
mod report;
#[path = "workload/scene.rs"]
mod workload_scene;
#[path = "workload/chunks.rs"]
mod workload_chunks;

use common::renderer_at;
use riode_core::foundation::Color;
use riode_engine_wgpu::EncodeCensus;
use workload_scene::{Totals, FRAMES, WARMUP};

/// Renders the workload and prints the baseline. Not an assertion of a budget: the numbers are the
/// output, and a threshold here would be a guess dressed as a test.
#[test]
fn baseline_workload() {
    riode_core::runtime::set_renderer_timing_enabled(true);
    // `RIODE_CENSUS=0` runs the same workload with the census off, which is the A/B for what the
    // census itself costs — the `  in ...` lines are attribution, but the counters behind them are
    // incremented on the encode path.
    riode_engine_wgpu::set_encode_census_enabled(
        std::env::var("RIODE_CENSUS").as_deref() != Ok("0"),
    );
    let (mut renderer, _readback) = renderer_at(workload_scene::WIDTH, workload_scene::HEIGHT);
    let mut bench = workload_chunks::Bench::new();
    let idle = workload_scene::hover_idle();
    let mut totals = Totals::default();
    let mut uncovered = (0.0f32, 0.0f32);
    let mut census = EncodeCensus::default();

    let arm = if std::env::var_os("RIODE_REFERENCE").is_some() {
        "reference (every reuse off)"
    } else {
        "default"
    };

    for frame in 0..WARMUP + FRAMES {
        let marker_x = 24.0 + (frame as f32 * workload_scene::STEP) % (common::WIDTH as f32 - 48.0);
        let n = workload_scene::cards().max(1);
        let hovered = if idle { 0 } else { frame % n };
        let previous = (frame + n - 1) % n;
        // Nothing changed inside the panel when the hover is idle: the frame is damage only.
        let changed: Vec<usize> = if idle {
            Vec::new()
        } else if hovered == previous {
            vec![hovered]
        } else {
            vec![hovered, previous]
        };
        let scene = bench.scene(marker_x, hovered);
        let damage = workload_scene::damage_for(marker_x, &changed);
        let counters = {
            let before = renderer.last_coverage();
            let counters = renderer
                .render_scene_offscreen_counted(&scene, Color::hex(0x11131C), &damage)
                .expect("render");
            let after = renderer.last_coverage();
            if after != before {
                uncovered.0 += after.intermediate_px;
                uncovered.1 += after.frame_px;
            }
            counters
        };
        if frame >= WARMUP {
            totals.add(&counters);
            if let Some(frame_census) = renderer.last_encode_census() {
                census.merge(&frame_census);
            }
        }
    }

    report::report(arm, &totals, &census, uncovered);

    assert!(
        totals.scene_build_ns > 0,
        "renderer timings were not collected, so this run measured nothing"
    );
    assert_eq!(
        uncovered.0, 0.0,
        "the workload left an intermediate uncovered, so the numbers describe a wrong frame"
    );
}
