// 38Components.mdx, fence 8 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode::input::{Callback, ClickInfo, PointerEvent};
use riode::Props;   // the `#[props(...)]` record derive

// one member per event the component accepts
#[derive(Clone, Props)]
#[props(default_namespace = "on")]
pub struct Pg38_F8_Listener {
    pub click:        Callback<ClickInfo>,        // empty = never declared, and bubbles
    pub pointer_down: Callback<PointerEvent>,
}

#[component]
pub fn Pg38_F8_Chip(#[expand] on: Pg38_F8_Listener, label: &'static str) -> impl IntoElement {
    view! {
        // a Callback *is* a closure; empty forwards one that bubbles
        <g w=120 h=40 on:click={on.click}>
            {label}
        </g>
    }
}
