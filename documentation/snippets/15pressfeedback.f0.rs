// 15PressFeedback.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g p=8 rounded=8 fill="#2563eb"
               if @pressed { p=6 }
               if @hovered { fill="#3b82f6" }>
                "press me"
            </g>
        </g>
    }
}
