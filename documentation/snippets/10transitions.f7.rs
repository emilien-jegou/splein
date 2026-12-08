// 10Transitions.mdx, fence 7 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g transition="spring:snappy" exit="opacity 0" />        // rides the spring
            <g transition="spring:snappy" exit="opacity 0 ease 0.15" /> // a timed leave
        </g>
    }
}
