// Responsibility: Scroll demo release-style entry point.

use riode::prelude::*;

fn main() {
    let config = App::config()
        .title("Scroll · Thumb · Selection")
        .size(800, 600)
        .background(0x0E0E10)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .hot_reload(true);
    config.run(scroll_demo::Page);
}
