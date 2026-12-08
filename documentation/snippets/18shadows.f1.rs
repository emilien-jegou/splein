// 18Shadows.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g shadow="0 8 24 0 #00000066" />
            <g shadow={Shadow::drop((0, 8), 24, Color::hex_alpha(0x000000, 0.40))} />
        </g>
    }
}
