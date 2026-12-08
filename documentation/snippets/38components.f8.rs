// 38Components.mdx, fence 8 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

use riode::input::{ClickInfo, Handler, PointerEvent};
use riode::Props;   // the `#[props(...)]` record derive

// one member per event the component accepts
#[derive(Clone, Props)]
#[props(default_namespace = "on")]
pub struct Pg38_F8_Listener {
    pub click:        Option<Handler<ClickInfo>>,
    pub pointer_down: Option<Handler<PointerEvent>>,
}

#[component]
pub fn Pg38_F8_Chip(#[expand] on: Pg38_F8_Listener, label: &'static str) -> impl IntoElement {
    let click = on.click.clone();
    view! {
        <g w=120 h=40 on:click={move |info: &ClickInfo| {
            if let Some(handler) = &click {
                handler.invoke(info);      // bubbles when the caller wrote nothing
            }
        }}>
            {label}
        </g>
    }
}
