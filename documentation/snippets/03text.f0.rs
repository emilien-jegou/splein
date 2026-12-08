// 03Text.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <text fs=15 fw="semibold">"Same weight, two spellings"</text>
            <text fs=15 fw=650>"A variable face between the steps"</text>
        </g>
    }
}
