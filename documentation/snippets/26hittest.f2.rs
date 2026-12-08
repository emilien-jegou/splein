// 26HitTest.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g hit-test="opaque">"a modal backdrop"</g>
        
            <g hit-test=HitTest::Opaque>"the same, as a value"</g>
        </g>
    }
}
