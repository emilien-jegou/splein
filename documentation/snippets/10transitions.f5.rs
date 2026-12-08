// 10Transitions.mdx, fence 5 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g enter="opacity 0 y 20" exit="opacity 0 y -20 ease 0.15 out" />
            <g enter="scale 0.94 opacity 0" exit="scale 1.04" />   // pops in small, leaves big
        </g>
    }
}
