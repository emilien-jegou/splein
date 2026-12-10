// 63Hooks.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg63_F0_Panel() -> impl IntoElement {
    // a quarter second, declared here instead of at the call site
    let exit = use_exit(Transition::ease(0.24));

    view! {
        <g p=16.0 rounded=12.0 opacity={move || 1.0 - exit.progress().get()}>
            "closing"
        </g>
    }
}
