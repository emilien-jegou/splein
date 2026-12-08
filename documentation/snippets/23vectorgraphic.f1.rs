// 23VectorGraphic.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg23_F1_Page() -> impl IntoElement {
    let d = "M 0 12 L 4 16 L 12 6 L 8 2 Z";

    view! {
        <row gap=12 items="center">
            // no w or h: the element is exactly the path
            <vec d={d} fill={Color::hex(0x2563EB)} />
            // a box scales it, so one path covers every size an app needs
            <vec d={d} fill={Color::hex(0x2563EB)} w=48 h=48 />
            <vec d={d} fill={Color::hex(0xE4E4E7)} w=96 h=96 />
        </row>
    }
}
