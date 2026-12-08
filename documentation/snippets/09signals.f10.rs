// 09Signals.mdx, fence 10 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg09_F10_Effected() -> impl IntoElement {
    let count = use_signal(0);
    let doubled = use_signal(0);
    use_effect(move || {
        doubled.set(count.get() * 2);
        || ()
    });

    view! {
        <col gap=8>
            "{count} doubled is {doubled}"
            <g on:click={move |_| count.increment()}>"+1"</g>
        </col>
    }
}
