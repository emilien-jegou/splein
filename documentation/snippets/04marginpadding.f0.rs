// 04MarginPadding.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g p="10%" />                    // 40 on every side inside a 400-point block
            <g p="10% 8pt" />                // a share horizontally, points vertically
            <g m="5%" />                     // outside the box, same rule
            <g p="10%" w=100 />              // still 40: the share is of the block, not of the box
        </g>
    }
}
