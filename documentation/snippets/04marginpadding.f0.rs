// 04MarginPadding.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g p=4 if @pressed { p=16 } />     // 4 at rest, 16 while pressed, 4 again after
        </g>
    }
}
