// 16DragReorder.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    let drag = drag!("x snap=0,110,220").bind();
    let shown = drag.value;                 // a Signal is a value: take it before the DragValue moves
    view! {
        <g attach=drag w=80 h=36>{format!("{:.1}", shown.get())}</g>
    }
}
