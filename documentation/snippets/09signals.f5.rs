// 09Signals.mdx, fence 5 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn Pg09_F5_bump(by: i32, count: Signal<i32>) {
    count.update(|n| *n += by);
}

#[component]
pub fn Pg09_F5_Copied() -> impl IntoElement {
    let count = use_signal(0);

    view! {
        <col gap=8>
            "{count}"
            <row gap=8>
                <g on:click={move |_| Pg09_F5_bump(1, count)}>"+1"</g>
                <g on:click={move |_| Pg09_F5_bump(10, count)}>"+10"</g>
            </row>
        </col>
    }
}
