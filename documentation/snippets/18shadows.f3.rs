// 18Shadows.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <col text:glyph-shadow="0 2 4 #00000066" text:fs=14>"legible over anything"</col>
            <col text:glyph-shadow={glyph_shadow!("0 2 4 #00000066")}>"the same value"</col>
        </g>
    }
}
