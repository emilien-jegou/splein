use riode::prelude::*;

#[path = "../common/fps.rs"]
mod fps;

#[path = "../common/stats.rs"]
mod stats;

fn main() {
    App::config()
        .title(shadow_lab::view::HOT_TITLE)
        .size(shadow_lab::view::HOT_WIDTH, shadow_lab::view::HOT_HEIGHT)
        .background(shadow_lab::view::HOT_BG)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .extension(fps::Fps::new())
        .extension(stats::Stats::new())
        .hot_reload(true)
        .run(|| shadow_lab::Page(PropsWhen::new()));
}
