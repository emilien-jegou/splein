// 48Effects.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    let muted = filter!("grayscale, saturate 0.5");    // one composed ColorMatrix
    view! {
        <g filter=muted />
    }
}
