// Responsibility: Fixture application entry point.

use riode::prelude::*;

#[path = "../common/fps.rs"]
mod fps;

#[path = "../common/stats.rs"]
mod stats;

fn main() {
    App::config()
        .title("Fixture — <img> override")
        .size(560, 340)
        .background(0x101014)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .extension(fps::Fps::new())
        .extension(stats::Stats::new())
        .run(fixture_img_override::Page);
}
