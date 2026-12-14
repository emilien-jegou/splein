// 84Units.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g w=240 />                 // 240 points
            <g w="240pt" />             // the same box, spelled out
            <g p="12pt 8px 5%" />       // one padding, three units — all legal on a spacing
        </g>
    }
}
