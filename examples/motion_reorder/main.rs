use riode::prelude::*;

#[path = "../common/fps.rs"]
mod fps;

#[path = "../common/stats.rs"]
mod stats;

fn main() {
    App::config()
        .title(motion_reorder::view::HOT_TITLE)
        .size(
            motion_reorder::view::HOT_WIDTH,
            motion_reorder::view::HOT_HEIGHT,
        )
        .background(motion_reorder::view::HOT_BG)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .extension(fps::Fps::new())
        .extension(stats::Stats::new())
        .hot_reload(true)
        .run(motion_reorder::Page);
}
