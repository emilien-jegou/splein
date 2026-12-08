// 11Transform.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            // one string, parsed while compiling; ops apply left to right
            <g transform="translate 12 4 rotate 45 scale 1.1" w=80 h=80 fill="#2A2A31" />
        
            // the same grammar as a value, parsed while compiling
            <g transform={transform!("rotate 45")} />
        </g>
    }
}
