// 38Components.mdx, fence 13 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[axes]
struct Pg38_F13_ButtonAxes {
    hovered: bool,
    pressed: bool,
}

#[component]
fn Pg38_F13_Button(#[axe(group)] axes: Pg38_F13_ButtonAxes, label: String) -> impl IntoElement {
    view! {
        <row @=axes w=120 h=40
             if @hovered { fill=0x27272A }
             if @pressed  { fill=0x3A3A44 }>
            {label}
        </row>
    }
}
