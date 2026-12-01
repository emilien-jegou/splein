// Responsibility: Runs the example primitive demo.

use riode::prelude::*;

#[path = "../common/fps.rs"]
mod fps;

fn main() {
    App::config()
        .title("Primitive extension — hello")
        .size(600, 240)
        .background(0x18181B)
        .backend_factory(riode_engine_wgpu::create_backend)
        .parse_cli()
        .extension(fps::Fps::new())
        .run(|| primitive_demo::Page(PropsWhen::new()));
}
