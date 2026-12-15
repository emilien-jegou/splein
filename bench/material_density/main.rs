// Responsibility: Runs the material-density workload and records its measured frame window.

mod view;

use riode::prelude::*;

use view::{boxes, Material};

fn main() {
    // Taken before anything is read or allocated: startup is measured from here.
    let process_started_at = std::time::Instant::now();
    // What turns a stall into a counted number; `bench/README.md` says why a bench process pays for it.
    riode_engine_wgpu::set_encode_census_enabled(
        std::env::var("RIODE_CENSUS").as_deref() != Ok("0"),
    );
    let run = riode_bench::BenchRun::from_env(process_started_at)
        .expect("the benchmark environment riode-bench run provides");
    // What a stored run has to say for itself: the shape it walked, and the material it carried.
    let material = Material::of(&run.scenario);
    let count = boxes();
    run.handle
        .set_metadata("density_boxes", count)
        .expect("record the box count");
    run.handle
        .set_metadata("density_material", material.name())
        .expect("record the arm's material");

    App::config()
        .title("Forcefloat Riode material density benchmark")
        .size(1024, 760)
        .resizable(false)
        .background(0x11131C)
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
        .run(move || view::Page(material, count).into_element());
    run.handle.finish();
}
