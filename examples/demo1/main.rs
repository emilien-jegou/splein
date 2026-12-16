// Responsibility: Demo1 application entry point with self-hosted live reload.
use riode::prelude::*;

#[path = "../common/fps.rs"]
mod fps;

#[path = "../common/stats.rs"]
mod stats;

fn main() {
    App::config()
        .title("Aurora — Paper 1 Showcase")
        .size(900, 700)
        .background(0xFFFFFF)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .extension(fps::Fps::new())
        .extension(stats::Stats::new())
        // The declared tree is served to AT-SPI clients from a backend thread: role/label on a
        // group is what a screen reader reads, and this is the one line that publishes it.
        .extension(riode::atspi_host())
        .hot_reload(true)
        .run(demo1::Page);
}
