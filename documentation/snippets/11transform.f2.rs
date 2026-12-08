// 11Transform.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg11_F2_Pulse() -> impl IntoElement {
    let scale = use_signal(1.0f32);

    view! {
        <g w=80 h=40 rounded=10 fill="#2563EB"
           transform={move || Transform::from_scale(scale.get(), scale.get())} />
    }
}
