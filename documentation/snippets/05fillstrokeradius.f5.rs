// 05FillStrokeRadius.mdx, fence 5 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() {
    let _ = {
    let surface: Color = fill!("#1C1C22");
    let sky: Gradient = fill!("linear-gradient(90deg, #ff0000, #0000ff)");
    let edge: (Measure, Color) = stroke!("1 #FFFFFF11");
    let ring: (Measure, Color, Measure) = outline!("2 #00000066");
    let radius: Length = Length::from(8.0);   // a Rust-side radius is points; `rounded="8pt"` is the written form
    let cut = shape!("squircle 12pt 2.4");
    let faded = filter!("saturate 1.2");
    let drop = glyph_shadow!("0pt 4pt 8pt #00000066");
    let tilted = transform!("scale 1.2 rotate 3");
    let cut_out = mask!("box(8)");
    };
}
