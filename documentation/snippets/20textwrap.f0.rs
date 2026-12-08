// 20TextWrap.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <text wrap="balance">"a short display heading"</text>
        
            <text wrap=text::TextWrap::Wrap>"break at word boundaries"</text>
        </g>
    }
}
