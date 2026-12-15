// Responsibility: Printing the workload baseline table.

use crate::workload_scene::Totals;
use riode_engine_wgpu::EncodeCensus;

/// Prints the collected counters. Every per-frame figure is a mean over the measured frames, and
/// every `us` line is time the renderer attributed to that phase — CPU time except the `gpu ` lines,
/// which are device time from the timestamp queries. `us` takes nanoseconds.
pub(crate) fn report(arm: &str, totals: &Totals, census: &EncodeCensus, uncovered: (f32, f32)) {
    let frames = totals.frames.max(1) as f64;
    report_header(arm, totals);
    report_census(census, frames);
    report_gpu(totals, uncovered);
}

/// The run's shape and the CPU-side phase means.
fn report_header(arm: &str, totals: &Totals) {
    println!("\n=== renderer workload baseline — arm: {arm} ===");
    println!("chunks: {}", crate::workload_scene::layout_name());
    println!(
        "hover: {}",
        if crate::workload_scene::hover_idle() {
            "idle (nothing changes, a region is repainted over the panel)"
        } else {
            "cycle (one card changes per frame)"
        }
    );
    println!(
        "scene: {} frosted cards + {} shadows, {} frames (+{} warm-up), {}x{}",
        crate::workload_scene::cards(),
        crate::workload_scene::cards(),
        totals.frames,
        crate::workload_scene::WARMUP,
        crate::workload_scene::WIDTH,
        crate::workload_scene::HEIGHT
    );
    us("scene_build (CPU)", totals.mean(totals.scene_build_ns));
    us("upload (CPU)", totals.mean(totals.upload_cpu_ns));
    us("encode+submit (CPU)", totals.mean(totals.encode_submit_cpu_ns));
    us(
        "renderer total (CPU)",
        totals.mean(
            totals.scene_build_ns + totals.upload_cpu_ns + totals.encode_submit_cpu_ns,
        ),
    );
    count("ops / frame", totals.mean(totals.scene_ops));
    count("rect vertices / frame", totals.mean(totals.rect_vertices));
    count("uploaded bytes / frame", totals.mean(totals.uploaded_bytes));
    fixed("chunk cache hits / frame", totals.mean(totals.chunk_hits));
    fixed("chunk cache misses / frame", totals.mean(totals.chunk_misses));
    // What the hits cost: a replay re-emits the chunk's ops and copies its vertices, so the pair
    // says whether a frame that hit the cache did any work at all (R23).
    count("replayed ops / frame", totals.mean(totals.replay_ops));
    count("replayed vertices / frame", totals.mean(totals.replay_vertices));
}

/// The pass/draw census: II.8's two denominators side by side, plus what the
/// planner and the clip took out of the stream — a draw count alone cannot say
/// whether the encoder's cost is per draw or per pass.
fn report_census(census: &EncodeCensus, frames: f64) {
    fixed("passes / frame", census.passes as f64 / frames);
    fixed(
        "of which layer content passes",
        census.layer_passes as f64 / frames,
    );
    fixed(
        "of which composite passes",
        census.composite_passes as f64 / frames,
    );
    fixed(
        "of which pyramid passes",
        census.pyramid_passes as f64 / frames,
    );
    fixed("snapshot copies / frame", census.copies as f64 / frames);
    fixed("effect draws / frame", census.materials as f64 / frames);
    fixed("draws / frame", census.draws as f64 / frames);
    fixed("draws merged by the plan / frame", census.merged as f64 / frames);
    fixed(
        "draws a bindless lane would merge / frame",
        census.texture_blocked as f64 / frames,
    );
    fixed(
        "draws culled by a repaint clip / frame",
        census.culled as f64 / frames,
    );
    fixed(
        "layers culled by a repaint clip / frame",
        census.culled_layers as f64 / frames,
    );
    fixed(
        "target rebuilds / frame",
        census.target_rebuilds as f64 / frames,
    );
    us("  in start_pass", census.start_pass_ns as f64 / frames);
    us(
        "  in snapshot copy",
        census.copy_ns as f64 / frames,
    );
    us(
        "  ensuring layer targets",
        census.targets_ns as f64 / frames,
    );
    us(
        "  in backdrop pyramids",
        census.pyramid_ns as f64 / frames,
    );
    us(
        "  in layer open passes",
        census.layer_open_ns as f64 / frames,
    );
    us(
        "  in composite passes",
        census.composite_ns as f64 / frames,
    );
    us(
        "  in chain passes",
        census.chain_pass_ns as f64 / frames,
    );
    us("  in uniform flush", census.flush_ns as f64 / frames);
    us(
        "  in encoder finish",
        census.finish_ns as f64 / frames,
    );
    us(
        "  in queue.submit",
        census.submit_ns as f64 / frames,
    );
    fixed("  bind groups / frame", census.bind_groups as f64 / frames);
    fixed(
        "  bind group reuses / frame",
        census.bind_group_hits as f64 / frames,
    );
    us(
        "  creating bind groups",
        census.bind_groups_ns as f64 / frames,
    );
    // The effect draw split: setup and upload and issue partition the total, and the bind time
    // above is a sub-span of the third rather than a fourth share.
    us(
        "  in effect draws",
        census.materials_ns as f64 / frames,
    );
    us(
        "    preparing them",
        census.effect_setup_ns as f64 / frames,
    );
    us(
        "    uploading their data",
        census.effect_upload_ns as f64 / frames,
    );
    us(
        "    issuing them",
        census.effect_issue_ns as f64 / frames,
    );
}

/// GPU time per pass kind, from the timestamp queries — the other half of the
/// split: the CPU lines say what recording the frame cost, these say what the
/// device then spent. A phase absent from the frame is printed as `-` rather
/// than 0, so "did not run" and "was free" stay distinguishable.
fn report_gpu(totals: &Totals, uncovered: (f32, f32)) {
    let mut gpu_total_ns = 0.0;
    let mut gpu_measured = false;
    for slot in 0..crate::workload_scene::GPU_PHASES {
        if let Some(mean) = totals.gpu_mean(slot) {
            gpu_total_ns += mean;
            gpu_measured = true;
            us(
                &format!("gpu {}", crate::workload_scene::GPU_PHASE_NAMES[slot]),
                mean,
            );
        }
    }
    if gpu_measured {
        us("gpu marked passes / frame", gpu_total_ns);
    } else {
        println!("{:<28} {:>12}", "gpu marked passes / frame", "-");
    }
    println!("{:<28} {:>12.0} px2", "intermediate uncovered (sum)", uncovered.0);
    println!("{:<28} {:>12.0} px2", "frame uncovered (sum)", uncovered.1);
    println!();
}

fn us(label: &str, value: f64) {
    println!("{label:<28} {:>12.1} us", value / 1000.0);
}

fn count(label: &str, value: f64) {
    println!("{label:<28} {:>12}", value as u64);
}

fn fixed(label: &str, value: f64) {
    println!("{label:<28} {value:>12.2}");
}
