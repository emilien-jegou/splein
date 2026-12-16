use riode::prelude::*;

#[path = "../common/fps.rs"]
mod fps;

#[path = "../common/stats.rs"]
mod stats;

fn main() {
    App::config()
        .title(demo3::view::HOT_TITLE)
        .size(demo3::view::HOT_WIDTH, demo3::view::HOT_HEIGHT)
        .background(demo3::view::HOT_BG)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .extension(fps::Fps::new())
        .extension(stats::Stats::new())
        .hot_reload(true)
        .run(demo3::Page);
}
