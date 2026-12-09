// 03Text.mdx, fence 7 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <text fs=15 color="#9CA3AF">"a static run"</text>
        
            <text fs=15 color=Color::hex(0x9CA3AF)>        // the same colour, spelled as a value
                "a static run"
            </text>
        
            <text fs=15 color=Color::hex_alpha(0x9CA3AF, 0.6)>     // with an explicit alpha
                "a static run"
            </text>
        </g>
    }
}
