// 04MarginPadding.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g pl="50%" />                   // a gutter that is half the block wide
            <g px="10%" py="2px" />          // a share horizontally, a device pixel vertically
        </g>
    }
}
