// 64Primitives.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode::GroupMarkerProps;   // the paint-marker bundle: what a box can be handed whole

#[component]
pub fn Pg64_F3_Card(paint: GroupMarkerProps) -> impl IntoElement {
    view! { <g {..paint} rounded=12 p=16 /> }
}
