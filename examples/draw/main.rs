// Responsibility: The draw demo's release-style entry point.

use riode::prelude::*;

#[path = "../common/fps.rs"]
mod fps;

#[path = "../common/stats.rs"]
mod stats;

fn main() {
    let config = App::config()
        .title("Draw")
        .size(1500, 940)
        .background(0xFBFBFC)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .extension(fps::Fps::new())
        .extension(stats::Stats::new())
        .hot_reload(true);
    config.run(draw::Page);
}
