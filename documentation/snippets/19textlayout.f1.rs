// 19TextLayout.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <text split="words">"each word arrives on its own"</text>
            <text mask="lines">"revealed line by line"</text>
        </g>
    }
}
