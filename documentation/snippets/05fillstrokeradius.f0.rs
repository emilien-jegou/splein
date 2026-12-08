// 05FillStrokeRadius.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g stroke="1 white" />                  // a word, in a prop that takes a colour *after* a width
            <g shadow="0 2 4 #00000033, 0 8 24" />  // a hex colour, in a shadow layer
            <g fill="transparent" />                // the absence of paint
        </g>
    }
}
