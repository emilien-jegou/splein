// 01ViewMacro.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode::paint::props::{fill, rounded};

#[component]
pub fn Pg01_F1_Sheet() -> impl IntoElement {
    // a spec plus its signals, recalled across rebuilds
    let drag = DragSpec::default().axis(DragAxis::X).bounds(0.0, 200.0).bind();
    // read the signal before the behavior moves into the tag: `DragValue` is not `Clone`
    let value = drag.value;

    view! {
        <g attach=drag w=40 h=40 rounded=8 fill="#2563EB">
            {value}
        </g>
    }
}
