// 02Group.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg02_F2_Pair() -> impl IntoElement {
    view! {
        // vertical normally; side by side while hovered, with its own gap
        <col gap=8 if @hovered { row gap=40 }>
            <g w=40 h=40 />
            <g w=40 h=40 />
        </col>
    }
}
