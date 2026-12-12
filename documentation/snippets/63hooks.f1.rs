// 63Hooks.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

#[component]
pub fn Pg63_F1_Toast() -> impl IntoElement {
    // a third of a second, then it is settled
    let enter = use_enter(Transition::ease(0.32));

    view! {
        <g p=12.0 rounded=8.0 opacity={enter.progress()}>
            "saved"
        </g>
    }
}
