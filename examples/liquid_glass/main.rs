use riode::prelude::*;

fn main() {
    App::config()
        .title(liquid_glass::view::HOT_TITLE)
        .size(
            liquid_glass::view::HOT_WIDTH,
            liquid_glass::view::HOT_HEIGHT,
        )
        .background(liquid_glass::view::HOT_BG)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .hot_reload(true)
        .run(liquid_glass::Page);
}
