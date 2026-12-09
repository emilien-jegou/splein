// 66Images.mdx, fence 5 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg66_F5_Avatar(radius: Signal<f32>) -> impl IntoElement {
    view! { <img src="./avatar.png" w=48 h=48 rounded={radius} /> }
}
