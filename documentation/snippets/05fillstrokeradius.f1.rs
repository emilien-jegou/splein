// 05FillStrokeRadius.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <vec d="M 0 0 L 120 0" stroke="1 #ffffff30 dash(4 2)" />   // a dashed rule
            <vec d="M 0 0 L 120 0" stroke="1 #ffffff30 dash(1 4) cap(round)" />   // a dotted one
        </g>
    }
}
