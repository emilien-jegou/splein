// 21AutoGrid.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <row cols="repeat(auto-fit, 180)" gap=12>
                <g w="fill"> "spans one cell, and can be as wide as you like inside it" </g>
            </row>
        </g>
    }
}
