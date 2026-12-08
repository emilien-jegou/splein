// 64Primitives.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode::paint::props::{fill, shadow, stroke};   // the markers these attributes name
use riode::paint::Shape;

fn Pg64_F2_painted() -> impl IntoElement {
    view! {
        <g w=200 h=80>
            <g fill="#336699" />                                        // the string form
            <g fill={Gradient::linear(90.0, [(0.0, 0xFF0000), (0.6, 0x0000FF)])} />
            <g fill={Color::hex_alpha(0x18181B, 0.8)} />                // the Rust forms
            <g shadow={Shadow::drop((0, 8), 24, "#00000066")} />
            <g stroke={(2.0, Color::WHITE)} />
            <g shape={Shape::rounded(12.0)} />
        </g>
    }
}
