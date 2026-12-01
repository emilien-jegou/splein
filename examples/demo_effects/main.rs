// Responsibility: Demo-effects application entry point with self-hosted live reload.

use riode::prelude::*;

#[path = "../common/fps.rs"]
mod fps;

#[path = "../common/stats.rs"]
mod stats;

fn main() {
    App::config()
        .title("Aurora — Effects & Blending Showcase")
        .size(960, 680)
        .background(0x111116)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .extension(fps::Fps::new())
        .extension(stats::Stats::new())
        .hot_reload(true)
        .run(|| demo_effects::Page(PropsWhen::new()));
}
