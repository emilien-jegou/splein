// Responsibility: Bounce demo entry point (self-hosted live reload).

use riode::prelude::*;

fn main() {
    App::config()
        .title("Bounce · reactive engine probe")
        .size(420, 560)
        .background(0x0E0E10)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .hot_reload(true)
        .run(bounce::Page);
}
