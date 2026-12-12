// 07Alignment.mdx, fence 4 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <row items="baseline" gap=8>
            <g text:fs=24>"120"</g>
            <g text:fs=14 self-align="end">"EUR"</g>   // bottom-aligned, out of the group
        </row>
    }
}
