// 02Group.mdx, fence 10 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g text:fs=9><g>"Hello"</g></g>        // "Hello" is 14px: the outer box has no run of its own
    }
}
