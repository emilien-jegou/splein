// 33DynamicProp.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg33_F1_Tint() -> impl IntoElement {
    let accent = use_signal(Color::hex(0x2563EB));
    let wash = accent.map(|c| Paint::from(c.with_alpha(0.2)));   // Computed<Paint>

    view! {
        <col gap=8>
            <g w=80 h=40 fill={move || Paint::from(accent.get())} />
            <g w=80 h=40 fill={wash} />
        </col>
    }
}
