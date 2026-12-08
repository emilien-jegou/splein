// 48Effects.mdx, fence 5 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g fill="#101014" blur=8 />            // the shorthand: frost over the backdrop
            <g blur=8 />                             // the shorthand, which lowers to the blur stage
        </g>
    }
}
