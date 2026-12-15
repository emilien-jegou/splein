// Responsibility: Runs the pacing workload and records its frame window, resizable for the ramp.

mod view;

use riode::prelude::*;

fn main() {
    // Taken before anything is read or allocated: startup is measured from here.
    let process_started_at = std::time::Instant::now();
    // What turns a stall into a counted number; `bench/README.md` says why a bench process pays for it.
    riode_engine_wgpu::set_encode_census_enabled(
        std::env::var("RIODE_CENSUS").as_deref() != Ok("0"),
    );
    let run = riode_bench::BenchRun::from_env(process_started_at)
        .expect("the benchmark environment riode-bench run provides");
    // Only the ramp scenarios resize: a fixed window is what every other measurement needs, and a
    // compositor free to change the geometry mid-run would move the viewport under the counters.
    let resizable = run.scenario.contains("ramp");
    // The page ticks at the rate the runner asked for, so 60 and 120 Hz change the wake deadline and
    // not the amount of work in a frame.
    let pacing_hz = run.pacing_hz;
    // The column's length, which a load climb raises until the deadline breaks.
    let paragraphs = view::paragraphs();
    run.handle
        .set_metadata("pacing_paragraphs", paragraphs as u64)
        .expect("record the column's length");
    // The requested rate is compared against the observed interval, so the run records both.
    run.handle
        .set_metadata("pacing_hz", run.pacing_hz)
        .expect("record the requested frame rate");

    App::config()
        .title("Forcefloat Riode pacing benchmark")
        .size(720, 520)
        .resizable(resizable)
        .background(0xFFFFFF)
        .backend_factory(riode_engine_wgpu::create_backend)
        // The embedded face only: a host's font set changes advances and raster cost, and
        // a number that moves with the machine is not a measurement of the framework.
        .system_fonts(false)
        // 0 is uncapped: a window then takes the time its work takes instead of the
        // display's, which is what makes a short burst of frames a cheap sample.
        .fps_limit(if run.pacing_hz == 0 {
            FpsLimit::Uncapped
        } else {
            FpsLimit::Custom(run.pacing_hz)
        })
        .extension(run.extension)
        .run(move || view::Page(pacing_hz, paragraphs).into_element());
    run.handle.finish();
}
