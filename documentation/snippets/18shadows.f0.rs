// 18Shadows.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g rounded=12 fill="#1C1C22" shadow="0 2 4 #00000033, 0 8 24" />
        </g>
    }
}
