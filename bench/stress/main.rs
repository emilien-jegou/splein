// Responsibility: Runs the stress workload and records its measured frame window.

mod view;

use riode::prelude::*;

use view::Arm;

fn main() {
    // Taken before anything is read or allocated: startup is measured from here.
    let process_started_at = std::time::Instant::now();
    // What turns a stall into a counted number; `bench/README.md` says why a bench process pays for
    // it. The census is the only instrument that can say *which* pass of a 200 ms frame it was.
    riode_engine_wgpu::set_encode_census_enabled(
        std::env::var("RIODE_CENSUS").as_deref() != Ok("0"),
    );
    let run = riode_bench::BenchRun::from_env(process_started_at)
        .expect("the benchmark environment riode-bench run provides");
    let arm = Arm::of(&run.scenario);
    let quads = view::quads();
    let depth = view::depth();
    let count = view::count();
    run.handle
        .set_metadata("stress_arm", arm.name())
        .expect("record the arm");
    run.handle
        .set_metadata("stress_quads", quads)
        .expect("record the overdraw factor");
    run.handle
        .set_metadata("stress_depth", depth)
        .expect("record the nesting depth");
    run.handle
        .set_metadata("stress_count", count)
        .expect("record the element count");

    App::config()
        .title("Forcefloat Riode stress benchmark")
        .size(1024, 760)
        .resizable(false)
        .background(0x0B0D14)
        .backend_factory(riode_engine_wgpu::create_backend)
        // The embedded face only: a host's font set changes advances and raster cost.
        .system_fonts(false)
        // Uncapped: a window then takes the time its work takes instead of the display's, which is
        // what makes a short burst of frames a sample of the work rather than of the display.
        .fps_limit(if run.pacing_hz == 0 {
            FpsLimit::Uncapped
        } else {
            FpsLimit::Custom(run.pacing_hz)
        })
        .extension(run.extension)
        .run(move || {
            // `count` is the arm's sweep variable: the overdraw factor for `overdraw`, the element
            // count for the three per-element arms, and unused by `nest`.
            let elements = if matches!(arm, Arm::Overdraw) {
                quads
            } else {
                count
            };
            view::Page(arm, elements, depth).into_element()
        });
    run.handle.finish();
}
