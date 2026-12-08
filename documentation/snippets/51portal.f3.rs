// 51Portal.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg51_F3_Page() -> impl IntoElement {
    let layer = use_portal();

    view! {
        <col w="fill" gap=8>
            "Card title"
            <g ref=layer w="fill" h=120.0 />
        </col>
    }
}
