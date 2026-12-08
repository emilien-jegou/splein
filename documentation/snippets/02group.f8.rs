// 02Group.mdx, fence 8 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g text:fs=9><g>"Hello"</g></g>        // "Hello" is 14px: the outer box has no run of its own
        </g>
    }
}
