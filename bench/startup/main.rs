// Responsibility: Runs the startup benchmark application and records its measured frame window.

mod view;

use riode::prelude::*;

fn main() {
    let process_started_at = std::time::Instant::now();
    let scenario = std::env::var("RIODE_BENCH_SCENARIO")
        .expect("RIODE_BENCH_SCENARIO must be set by riode-bench");
    let page = scenario
        .rsplit('.')
        .next()
        .expect("scenario has a page selector")
        .to_owned();
    let config = App::config()
        .title(format!("Forcefloat Riode memory benchmark: {page}"))
        .size(800, 600)
        .resizable(false)
        .background(Color::WHITE)
        .backend_factory(riode_engine_wgpu::create_backend);

    let store_root = std::env::var("RIODE_BENCH_STORE").expect("benchmark store missing");
    let run_id = std::env::var("RIODE_BENCH_RUN_ID").expect("benchmark run ID missing");
    let warmup_frames = std::env::var("RIODE_BENCH_WARMUP_FRAMES")
        .expect("warmup frame count missing")
        .parse()
        .expect("warmup frame count must be an integer");
    let sample_frames = std::env::var("RIODE_BENCH_SAMPLE_FRAMES")
        .expect("sample frame count missing")
        .parse()
        .expect("sample frame count must be an integer");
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
        .expect("create startup benchmark recording");
    extension.set_process_started_at(process_started_at);
    handle
        .set_metadata("startup_page", page)
        .expect("record startup page");
    handle
        .set_metadata("startup_hot_reload", false)
        .expect("record hot-reload policy");

    config
        .hot_reload(false)
        .extension(extension)
        .run(view::Page);
    handle.finish();
}
