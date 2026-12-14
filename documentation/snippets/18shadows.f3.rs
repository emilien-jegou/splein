// 18Shadows.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <col text:glyph-shadow="0pt 2pt 4pt #00000066" text:fs=14>"legible over anything"</col>
            <col text:glyph-shadow=glyph_shadow!("0pt 2pt 4pt #00000066")>"the same value"</col>
        </g>
    }
}
