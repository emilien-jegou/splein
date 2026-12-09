// 05FillStrokeRadius.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() {
    let _ = {
    let surface: Color = fill!("#1C1C22");
    let sky: Gradient = fill!("linear-gradient(90deg, #ff0000, #0000ff)");
    let edge: (f32, Color) = stroke!("1 #FFFFFF11");
    let ring: (f32, Color, f32) = outline!("2 #00000066");
    let radius: f32 = 8.0;   // `rounded=` takes one number, so it has no grammar and no macro
    let cut = shape!("squircle 12 2.4");
    let faded = filter!("saturate 1.2");
    let drop = glyph_shadow!("0 4 8 #00000066");
    let tilted = transform!("scale 1.2 rotate 3");
    let cut_out = mask!("box(8)");
    };
}
