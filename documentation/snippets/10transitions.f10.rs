// 10Transitions.mdx, fence 10 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg10_F10_Panel() -> impl IntoElement {
    let exit = use_exit(Transition::ease(0.24));
    let fade = move || 1.0 - exit.progress().get();

    view! {
        <g p=16.0 rounded=12.0 opacity={fade}>
            "closing"
        </g>
    }
}
