// 37Fonts.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <text variations="wght 600">"spelled as a literal"</text>

            <text variations=text::Variations::parse("wght 600")>"the same axes, as a value"</text>
        </g>
    }
}
