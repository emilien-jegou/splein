// 10Transitions.mdx, fence 4 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g transition="spring:snappy" />                       // checked while compiling
            <g transition={transition!("ease-out 250ms")} />        // the same value, built first
        </g>
    }
}
