// 10Transitions.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g transition={Transition::spring(Spring::snappy())} />
            <g transition={Transition::ease(0.25)} />                  // 250 ms, linear
            <g transition={Transition::ease(0.25).out_cubic()} />      // the same, bent
        </g>
    }
}
