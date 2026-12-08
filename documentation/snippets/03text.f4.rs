// 03Text.mdx, fence 4 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <row gap=8 text:fs=13 text:color="#FFFFFF">"Sidebar"</row>
        </g>
    }
}
