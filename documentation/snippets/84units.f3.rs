// 84Units.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g p=(8, 16) />              // vertical, horizontal
            <g p=(8, 16, 24, 36) />      // top right bottom left
            <g p=(8, 16, _, 36) />       // the same, leaving the bottom unstated
            <col gap=(8, 16) />          // rows, then columns
        </g>
    }
}
