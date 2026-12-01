use riode::prelude::*;

#[path = "../common/fps.rs"]
mod fps;

fn main() {
    App::config()
        .title(motion_accordion::view::HOT_TITLE)
        .size(
            motion_accordion::view::HOT_WIDTH,
            motion_accordion::view::HOT_HEIGHT,
        )
        .background(motion_accordion::view::HOT_BG)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .extension(fps::Fps::new())
        .hot_reload(true)
        .run(|| motion_accordion::Page(PropsWhen::new()));
}
