// 80ComponentReference.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

use riode::prelude::*;
use riode::dsl::Children;

#[component]
fn Pg80_F1_Split(content: Children) -> impl IntoElement {
    view! {
        <row gap=12>
            <g w="fill">{content.place("left")}</g>
            <g w="fill">{content.place("right")}</g>
        </row>
    }
}
