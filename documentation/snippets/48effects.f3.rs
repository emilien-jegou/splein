// 48Effects.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg48_F3_Page() -> impl IntoElement {
    view! { <g filter={ColorMatrix::saturate(0.5)} /> }
}
