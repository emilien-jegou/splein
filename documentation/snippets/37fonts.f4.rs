// 37Fonts.mdx, fence 4 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <text features="tabular-nums">"0123456789 — all the same width"</text>
            <text features="smcp">"small caps run"</text>
        </g>
    }
}
