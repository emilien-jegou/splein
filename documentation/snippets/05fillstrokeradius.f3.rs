// 05FillStrokeRadius.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

#[component]
pub fn Pg05_F3_Swatch() -> impl IntoElement {
    let tint = use_signal(Color::hex(0x2563EB));

    view! {
        <g w=80 h=40 rounded=8 fill={move || Paint::from(tint.get())} />
    }
}
