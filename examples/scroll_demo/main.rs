// Responsibility: Scroll demo release-style entry point.

use riode::prelude::*;

#[path = "../common/fps.rs"]
mod fps;

#[path = "../common/stats.rs"]
mod stats;

fn main() {
    let config = App::config()
        .title("Scroll · Thumb · Selection")
        .size(800, 600)
        .background(0x0E0E10)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .extension(fps::Fps::new())
        .extension(stats::Stats::new())
        .extension(scroll_demo::autoscroll::DragScroll::new())
        .hot_reload(true);
    config.run(scroll_demo::Page);
}
