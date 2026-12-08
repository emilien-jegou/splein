// 05FillStrokeRadius.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg05_F2_Swatch() -> impl IntoElement {
    let tint = use_signal(Color::hex(0x2563EB));

    view! {
        <g w=80 h=40 rounded=8 fill={move || Paint::from(tint.get())} />
    }
}
