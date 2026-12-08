// 02Group.mdx, fence 7 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <col text:fs=40>
                <for i in 0..40><text fs=13>{format!("row {i}")}</text></for>
            </col>
        </g>
    }
}
