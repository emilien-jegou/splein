// Responsibility: Runs the scroll workload and records its measured frame window.

mod view;

use riode::prelude::*;

use view::Arm;

fn main() {
    // Taken before anything is read or allocated: startup is measured from here.
    let process_started_at = std::time::Instant::now();
    riode_engine_wgpu::set_encode_census_enabled(
        std::env::var("RIODE_CENSUS").as_deref() != Ok("0"),
    );
    let run = riode_bench::BenchRun::from_env(process_started_at)
        .expect("the benchmark environment riode-bench run provides");
    let arm = Arm::of(&run.scenario);
    let rows = view::rows();
    let flood_rows = view::flood_rows();
    let overscan = view::overscan();
    run.handle
        .set_metadata("scroll_arm", arm.name())
        .expect("record the arm");
    run.handle
        .set_metadata("scroll_rows", rows)
        .expect("record the logical row count");
    run.handle
        .set_metadata("scroll_flood_rows", flood_rows)
        .expect("record the mounted row count");
    run.handle
        .set_metadata("scroll_overscan", overscan)
        .expect("record the overscan");

    App::config()
        .title("Forcefloat Riode scroll storm benchmark")
        .size(1024, 760)
        .resizable(false)
        .background(0x0A0C12)
        .backend_factory(riode_engine_wgpu::create_backend)
        // The embedded face only: a host's font set changes advances and raster cost.
        .system_fonts(false)
        // Uncapped: the window takes the time its work takes instead of the display's, which is what
        // makes a short burst of frames a sample of the work rather than of the display.
        .fps_limit(if run.pacing_hz == 0 {
            FpsLimit::Uncapped
        } else {
            FpsLimit::Custom(run.pacing_hz)
        })
        .extension(run.extension)
        .run(move || view::Page(arm, rows, flood_rows, overscan).into_element());
    run.handle.finish();
}
