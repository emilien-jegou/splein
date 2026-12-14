// 04MarginPadding.mdx, fence 5 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g m="8pt 16pt 24pt 32pt" />                            // top right bottom left
            <g m=Margin::sides().top(8.0).right(16.0).bottom(24.0).left(32.0).call() />  // the same box, in Rust
            <g m="8pt 16pt" />                                 // vertical, horizontal
            <g m=Margin::symmetric(8.0, 16.0) />             // the same pair
        </g>
    }
}
