// 09Signals.mdx, fence 4 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg09_F4_Derived() -> impl IntoElement {
    let count = use_signal(0);
    let label = count.map(|n| match n {
        0 => String::from("empty"),
        1 => String::from("one item"),
        n => format!("{n} items"),
    });

    view! {
        <col gap=8>
            "{label}"
            <g on:click={move |_| count.increment()}>"add"</g>
        </col>
    }
}
