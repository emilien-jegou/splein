// 23VectorGraphic.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg23_F1_Icon() -> impl IntoElement {
    let accent = use_signal(Color::hex(0x2563EB));
    let edge = use_signal(Some(PathStroke::new(2.0, Color::WHITE)));

    view! {
        <col gap=8>
            <vec d="M 0 20 C 10 0 30 0 40 20 Z" fill={accent} />   // a Signal<Color>
            <vec d="M 0 0 L 40 40 Z" stroke={edge} />              // a Signal<Option<PathStroke>>
            <vec d="M 0 0 L 40 40 Z" stroke="2 #111111" />         // or the grammar
        </col>
    }
}
