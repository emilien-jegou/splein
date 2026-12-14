// 18Shadows.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g rounded=12 fill="#1C1C22" shadow="0pt 2pt 4pt #00000033, 0pt 8pt 24pt" />
    }
}
