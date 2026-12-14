// 18Shadows.mdx, fence 4 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <text glyph-shadow="0pt 2pt 4pt #00000066">"legible"</text>
            <text glyph-shadow=glyph_shadow!("0pt 2pt 4pt #00000066")>"the same value"</text>
        </g>
    }
}
