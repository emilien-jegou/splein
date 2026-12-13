// 21AutoGrid.mdx, fence 6 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <row cols=3 gap=12>
            <g span=(3, 1) h=48 />     // a header across all three columns
            <g at=(0, 1) h=120 />      // a sidebar pinned to the first column
            <g span=(2, 1) h=120 />    // a body across the other two
        </row>
    }
}
