// Responsibility: Scroll demo release-style entry point.

use riode::prelude::*;

fn main() {
    let mut app = App::config()
        .title("Scroll · Thumb · Selection")
        .size(800, 600)
        .background(0x0E0E10)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .hot_reload(true);

    if let Some(run_dir) = std::env::var_os("RIODE_BENCH_RUN_DIR") {
        let (extension, handle) =
            riode_bench::BenchExtension::create(run_dir).expect("create benchmark run directory");
        handle.scenario_start("scroll-demo.frame");
        app = app.extension(extension);
        app.run(scroll_demo::Page);
        handle.scenario_end("scroll-demo.frame");
        handle.finish();
    } else {
        app.run(scroll_demo::Page);
    }
}
