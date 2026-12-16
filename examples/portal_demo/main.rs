// Responsibility: Release driver for the portal demo — window chrome and the wgpu backend.

use riode::prelude::*;

#[path = "../common/fps.rs"]
mod fps;

#[path = "../common/stats.rs"]
mod stats;

fn main() {
    App::config()
        .title(portal_demo::view::HOT_TITLE)
        .size(portal_demo::view::HOT_WIDTH, portal_demo::view::HOT_HEIGHT)
        .background(portal_demo::view::HOT_BG)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .extension(fps::Fps::new())
        .extension(stats::Stats::new())
        .hot_reload(true)
        .run(portal_demo::Page);
}
