// Responsibility: Scroll demo release-style entry point.

use riode::prelude::*;

fn main() {
    let config = App::config()
        .title("Scroll · Thumb · Selection")
        .size(800, 600)
        .background(0x0E0E10)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli();

    if let Some(store_root) = std::env::var_os("RIODE_BENCH_STORE") {
        let run_id = std::env::var("RIODE_BENCH_RUN_ID")
            .expect("RIODE_BENCH_RUN_ID must be set by riode-bench record");
        let pacing_hz: u32 = std::env::var("RIODE_BENCH_PACING_HZ")
            .expect("RIODE_BENCH_PACING_HZ must be set")
            .parse()
            .expect("RIODE_BENCH_PACING_HZ must be an integer");
        let config = config.fps_limit(pacing_hz).hot_reload(true);
        let scenario = std::env::var("RIODE_BENCH_SCENARIO")
            .expect("RIODE_BENCH_SCENARIO must be set by riode-bench record");
        let warmup_frames = std::env::var("RIODE_BENCH_WARMUP_FRAMES")
            .expect("RIODE_BENCH_WARMUP_FRAMES must be set")
            .parse()
            .expect("RIODE_BENCH_WARMUP_FRAMES must be an integer");
        let sample_frames = std::env::var("RIODE_BENCH_SAMPLE_FRAMES")
            .expect("RIODE_BENCH_SAMPLE_FRAMES must be set")
            .parse()
            .expect("RIODE_BENCH_SAMPLE_FRAMES must be an integer");
        let (extension, handle) = riode_bench::BenchExtension::create_bounded(
            store_root,
            &run_id,
            scenario,
            warmup_frames,
            sample_frames,
        )
        .expect("create bounded benchmark recording");
        handle
            .set_metadata(
                "scrollview_logical_rows",
                scroll_demo::rows::SCROLL_VIEW_ROW_COUNT,
            )
            .expect("record ScrollView row count");
        handle
            .set_metadata(
                "virtual_logical_rows",
                scroll_demo::rows::benchmark_virtual_row_count(),
            )
            .expect("record virtualized list row count");
        handle
            .set_metadata("auto_scroll_interval_hz", scroll_demo::rows::AUTO_SCROLL_HZ)
            .expect("record auto-scroll interval");
        handle
            .set_metadata(
                "auto_scroll_step_px",
                scroll_demo::rows::AUTO_SCROLL_STEP_PX,
            )
            .expect("record auto-scroll step");
        handle
            .set_metadata(
                "virtual_auto_scroll",
                scroll_demo::rows::benchmark_virtual_auto_scroll(),
            )
            .expect("record virtual-list scroll mode");
        config.extension(extension).run(scroll_demo::Page);
        handle.finish();
    } else {
        config.hot_reload(true).run(scroll_demo::Page);
    }
}
