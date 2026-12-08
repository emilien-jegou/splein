// 38Components.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg38_F2_Card(children: Vec<Element>) -> impl IntoElement {
    view! {
        <col gap=8 p=16 rounded=12 fill="#1C1C22">
            {children}
        </col>
    }
}

// <Pg38_F2_Card>"inside"</Pg38_F2_Card>
