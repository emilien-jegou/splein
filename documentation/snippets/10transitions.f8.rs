// 10Transitions.mdx, fence 8 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <row gap=6 layout-motion="animate">
            <g> "a row that glides when the list reflows" </g>
            <g layout-motion="none"> "this one must jump" </g>
        </row>
    }
}
