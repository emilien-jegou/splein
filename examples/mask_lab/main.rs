// Responsibility: Boots the mask lab window and hands the frame to the demo loop.

use riode::prelude::*;

#[path = "../common/fps.rs"]
mod fps;

#[path = "../common/stats.rs"]
mod stats;

fn main() {
    App::config()
        .title(mask_lab::view::HOT_TITLE)
        .size(mask_lab::view::HOT_WIDTH, mask_lab::view::HOT_HEIGHT)
        .background(mask_lab::view::HOT_BG)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .extension(fps::Fps::new())
        .extension(stats::Stats::new())
        .hot_reload(true)
        .run(|| mask_lab::Page(PropsWhen::new()));
}
