// 10Transitions.mdx, fence 9 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <col gap=6>
            <g> "a row that glides when the list reflows" </g>
            <g layout-motion="none"> "this one must jump" </g>
        </col>
    }
}
