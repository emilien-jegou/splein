// 04MarginPadding.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g m="8 16 24 32" />                            // top right bottom left
            <g m=Margin::sides(8.0, 16.0, 24.0, 32.0) />     // the same box, in Rust
            <g m="8 16" />                                 // vertical, horizontal
            <g m=Margin::symmetric(8.0, 16.0) />             // the same pair
        </g>
    }
}
