// 05FillStrokeRadius.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode::paint::props::{fill, stroke};   // the markers a primitive-owned attribute names
use riode::paint::Shape;

fn Pg05_F1_painted() -> impl IntoElement {
    view! {
        <g w=200 h=80>
            <g fill="#336699" stroke="1 #ffffff1a" shape="rounded 4 8 16 8" />

            <g fill={Paint::solid(0x336699)}
               stroke={(1.0, Color::hex_alpha(0xffffff, 0.10))}
               shape={Shape::corners(4.0, 8.0, 16.0, 8.0)} />

            <g fill={Paint::gradient(Gradient::linear(90.0, [(0.0, 0xFF0000), (1.0, 0x0000FF)]))} />
        </g>
    }
}
