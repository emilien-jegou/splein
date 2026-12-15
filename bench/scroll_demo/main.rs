// Responsibility: Dedicated benchmark workload runner for scroll/list scenarios.

mod rows;
mod view;

use riode::prelude::*;

fn main() {
    let process_started_at = std::time::Instant::now();
    let scenario = std::env::var("RIODE_BENCH_SCENARIO")
        .expect("RIODE_BENCH_SCENARIO must be set by riode-bench record");
    let config = App::config()
        .title("Scroll Benchmark")
        .size(800, 600)
        .resizable(scenario == "scroll.scenario.resize_ramp")
        .background(0x0E0E10)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli();

    let store_root = std::env::var("RIODE_BENCH_STORE")
        .expect("RIODE_BENCH_STORE must be set by riode-bench record");
    let run_id = std::env::var("RIODE_BENCH_RUN_ID")
        .expect("RIODE_BENCH_RUN_ID must be set by riode-bench record");
    let pacing_hz: u32 = std::env::var("RIODE_BENCH_PACING_HZ")
        .expect("RIODE_BENCH_PACING_HZ must be set")
        .parse()
        .expect("RIODE_BENCH_PACING_HZ must be an integer");
    let warmup_frames: u64 = std::env::var("RIODE_BENCH_WARMUP_FRAMES")
        .expect("RIODE_BENCH_WARMUP_FRAMES must be set")
        .parse()
        .expect("RIODE_BENCH_WARMUP_FRAMES must be an integer");
    let sample_frames: u64 = std::env::var("RIODE_BENCH_SAMPLE_FRAMES")
        .expect("RIODE_BENCH_SAMPLE_FRAMES must be set")
        .parse()
        .expect("RIODE_BENCH_SAMPLE_FRAMES must be an integer");
    // The encoder counters cost a branch when off and are what turn a stall into a number. A bench
    // process is the one place that cost belongs to the measurement rather than to the app, so the
    // recorder's timing flag is not the only thing switched on here — but `RIODE_CENSUS=0` turns it
    // off, because a run with the census on is not comparable with the runs recorded before it
    // existed, and comparing those is the whole point of the database.
    riode_engine_wgpu::set_encode_census_enabled(
        std::env::var("RIODE_CENSUS").as_deref() != Ok("0"),
    );
    let (mut extension, handle) = riode_bench::BenchExtension::create_bounded()
        .store_root(store_root)
        .run_id(&run_id)
        .scenario_id(scenario)
        .warmup_frames(warmup_frames)
        .sample_frames(sample_frames)
        .call()
        .expect("create bounded benchmark recording");
    extension.set_process_started_at(process_started_at);
    handle
        .set_metadata("scrollview_logical_rows", rows::scrollview_row_count())
        .expect("record viewport row count");
    handle
        .set_metadata("virtual_logical_rows", rows::virtual_row_count())
        .expect("record virtualized list row count");
    handle
        .set_metadata("auto_scroll_interval_hz", rows::AUTO_SCROLL_HZ)
        .expect("record auto-scroll interval");
    handle
        .set_metadata("auto_scroll_step_px", rows::AUTO_SCROLL_STEP_PX)
        .expect("record auto-scroll step");
    handle
        .set_metadata("virtual_auto_scroll", rows::is_virtual_scroll())
        .expect("record virtual-list scroll mode");
    config
        .fps_limit(pacing_hz)
        .extension(extension)
        .run(view::Page);
    handle.finish();
}
