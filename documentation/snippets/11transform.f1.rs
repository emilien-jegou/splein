// 11Transform.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    // one string, parsed while compiling; ops apply left to right
    view! {
        <g>
            <g transform="translate 12pt 4pt rotate 45 scale 1.1" w=80 h=80 fill="#2A2A31" />

            // the same grammar as a value, parsed while compiling
            <g transform=transform!("rotate 45") />
        </g>
    }
}
