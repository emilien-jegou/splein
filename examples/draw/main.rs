// Responsibility: The draw demo's release-style entry point.

use riode::prelude::*;

fn main() {
    let config = App::config()
        .title("Draw")
        .size(1500, 940)
        .background(0xE9EAEE)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .hot_reload(true);
    config.run(draw::Page);
}
