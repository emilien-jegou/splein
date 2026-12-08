// 19TextLayout.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <text lh="1.4" ls="0.05em" align="center">"spelled as literals"</text>
        
            <text lh={riode::text::LineHeight::Multiple(1.4)} ls={riode::text::LetterSpacing::Em(0.05)}>
                "the same, as Rust values"
            </text>
        </g>
    }
}
