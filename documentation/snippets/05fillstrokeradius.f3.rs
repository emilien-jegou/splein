// 05FillStrokeRadius.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

use riode::paint::props::{fill, stroke};   // the markers a primitive-owned attribute names
use riode::paint::Shape;

fn Pg05_F3_painted() -> impl IntoElement {
    view! {
        <g w=200 h=80>
            <g fill="#336699" stroke="1 #ffffff1a" shape="rounded 4pt 8pt 16pt 8pt" />

            <g fill=Paint::solid(0x336699)
               stroke=(1.0, Color::hex_alpha(0xffffff, 0.10))
               shape=Shape::corners().tl(4.0).tr(8.0).br(16.0).bl(8.0).call() />

            <g fill=Paint::gradient(Gradient::linear(90.0, [(0.0, 0xFF0000), (1.0, 0x0000FF)])) />
        </g>
    }
}
