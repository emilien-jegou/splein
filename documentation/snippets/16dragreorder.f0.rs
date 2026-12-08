// 16DragReorder.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g drag="x snap=0,110,220 elastic=0.15 momentum" w=220 h=36 />
        </g>
    }
}
