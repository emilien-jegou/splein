// 25Context.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
fn Pg25_F3_Optional(#[context] label: Option<String>) -> impl IntoElement {
    let caption = label.unwrap_or_else(|| "unthemed".to_string());
    view! { <g w=120 h=24>{caption}</g> }
}
