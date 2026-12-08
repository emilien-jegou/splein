// 38Components.mdx, fence 7 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
fn Pg38_F7_Card(label: Prop<String>) -> impl IntoElement {   // live: read where it is consumed
    view! { <g>{label}</g> }
}

#[component]
fn Pg38_F7_Badge(label: String) -> impl IntoElement {        // a snapshot: read once, when the body runs
    view! { <g>{label}</g> }
}
