// 04MarginPadding.mdx, fence 4 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g p=4 if @pressed { p=16 } />     // 4 at rest, 16 while pressed, 4 again after
    }
}
