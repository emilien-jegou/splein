// 23VectorGraphic.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <vec d="M 0 0 L 40 40 Z" fill="#2563eb" />                    // both as grammar strings
            <vec d="M 0 0 L 40 40 Z" fill={Color::hex(0x2563EB)} />        // the fill as a value
            <vec d="M 0 0 L 40 40 Z" stroke="2 #ff0000" />                 // a stroke: width, then colour
            <vec d="M 0 0 L 40 40 Z" stroke={(2.0, Color::hex(0x336699))} />
        </g>
    }
}
