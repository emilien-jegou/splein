// 04MarginPadding.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g p=(8, 16) />                  // vertical, horizontal — the pair form
            <g p=(8, _) />                   // the bottom and top, and nothing horizontal
            <g p=(8, 16, 24, 36) />          // top right bottom left
            <g p=(8, 16, _, 36) />           // top right bottom left, with the bottom left alone
            <col gap=(8, 16) />              // rows, then columns
        </g>
    }
}
