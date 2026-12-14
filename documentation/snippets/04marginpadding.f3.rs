// 04MarginPadding.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g p=(8, _, _, 36) px=4 />       // top 8, left 36, and the two horizontal sides at 4
    }
}
