// 40PropReference.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g w=100 if @hovered { w=320 } />  // 320 while hovered, 100 otherwise
            <g if @hovered { w=320 } w=100 />  // always 100 — the plain write after the arm replaces the whole prop
        </g>
    }
}
