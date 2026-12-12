// 09Signals.mdx, fence 15 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

#[component]
pub fn Pg09_F15_Trap() -> impl IntoElement {
    let count = use_signal(0);
    // Read once, at build time: a plain value, not a live one.
    let snapshot = format!("{} items", count.get());

    view! {
        <col gap=8>
            "{count}"
            {snapshot}
            <g on:click={move |_| count.increment()}>"+1"</g>
        </col>
    }
}
