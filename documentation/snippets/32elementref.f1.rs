// 32ElementRef.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[axes]
pub struct Pg32_F1_FieldAxes {
    valid: bool,
    hovered: bool,
}

#[component]
pub fn Pg32_F1_Field(#[axe(group)] axes: Pg32_F1_FieldAxes) -> impl IntoElement {
    let row = use_ref();
    let valid = use_signal(true);

    // one declared interface, three kinds of source: a signal the body owns,
    // and the engine's own `hovered` bit for the element this handle names
    expose!(valid = valid);
    expose!(hovered = row.axis::<bool>("hovered"));

    view! { <g @=axes ref={row.clone()} w=120 h=40 /> }
}
