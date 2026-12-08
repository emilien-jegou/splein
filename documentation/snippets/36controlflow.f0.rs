// 36ControlFlow.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g fill="#2563EB"               // paint: the arm repaints the box
               if @hovered { fill="#3B82F6" }
               w=120                        // measure: the arm re-measures it
               if @hovered { w=132 } />
        </g>
    }
}
