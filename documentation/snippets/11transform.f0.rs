// 11Transform.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g transform="translate 4pt 8pt rotate 6" />                  // ops compose left to right
            <g transform=Transform::from_translation(4.0, 8.0) />     // the same, as a value
        </g>
    }
}
