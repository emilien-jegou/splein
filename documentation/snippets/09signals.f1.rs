// 09Signals.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

#[component]
pub fn Pg09_F1_Reading() -> impl IntoElement {
    let count = use_signal(0);
    let limit = use_signal(10);

    view! {
        <col gap=4>
            "{count} of {limit}"
        </col>
    }
}
