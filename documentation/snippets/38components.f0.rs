// 38Components.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg38_F0_Button(label: &'static str, on_press: riode::input::Handler<ClickInfo>) -> impl IntoElement {
    view! {
        <g
            p=10
            rounded=8
            fill="#2563eb"
            text:fs=13
            text:color="#FFFFFF"
            on:click={move |info: &ClickInfo| on_press.invoke(info)}
        >
            {label}
        </g>
    }
}
