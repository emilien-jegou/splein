// Responsibility: Lab demo entry point: four converted upstream glass shaders on one page.

use riode::prelude::*;

#[path = "../common/fps.rs"]
mod fps;

#[path = "../common/stats.rs"]
mod stats;

fn main() {
    App::config()
        .title(liquid_glass_lab::view::HOT_TITLE)
        .size(
            liquid_glass_lab::view::HOT_WIDTH,
            liquid_glass_lab::view::HOT_HEIGHT,
        )
        .background(liquid_glass_lab::view::HOT_BG)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .extension(fps::Fps::new())
        .extension(stats::Stats::new())
        .hot_reload(true)
        .run(|| liquid_glass_lab::Page(PropsWhen::new()));
}
