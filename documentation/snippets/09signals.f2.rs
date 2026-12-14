// 09Signals.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

#[component]
pub fn Pg09_F2_Calling() -> impl IntoElement {
    let count = use_signal(2);
    let doubled = use_memo(move || count() * 2);

    view! {
        <col gap=4>
            <g on:click={move |_| count.set(count() + 1)}>"+1"</g>
            "{count} / {doubled}"
        </col>
    }
}
