// 09Signals.mdx, fence 6 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn Pg09_F6_bump(by: i32, count: Signal<i32>) {
    count.update(|n| *n += by);
}

#[component]
pub fn Pg09_F6_Copied() -> impl IntoElement {
    let count = use_signal(0);

    view! {
        <col gap=8>
            "{count}"
            <row gap=8>
                <g on:click={move |_| Pg09_F6_bump(1, count)}>"+1"</g>
                <g on:click={move |_| Pg09_F6_bump(10, count)}>"+10"</g>
            </row>
        </col>
    }
}
