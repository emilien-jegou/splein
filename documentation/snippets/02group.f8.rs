// 02Group.mdx, fence 8 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <col text:fs=40>
            for i in 0..40 {
                <text fs=13>{format!("row {i}")}</text>
            }
        </col>
    }
}
