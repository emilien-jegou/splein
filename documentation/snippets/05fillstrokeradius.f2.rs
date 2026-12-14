// 05FillStrokeRadius.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g stroke="1 white" />                  // a word, in a prop that takes a colour *after* a width
            <g shadow="0pt 2pt 4pt #00000033, 0pt 8pt 24pt" />  // a hex colour, in a shadow layer
            <g fill="transparent" />                // the absence of paint
        </g>
    }
}
