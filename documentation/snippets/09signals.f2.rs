// 09Signals.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg09_F2_Reading() -> impl IntoElement {
    let count = use_signal(0);
    let limit = use_signal(10);

    view! {
        <col gap=4>
            "{count} of {limit}"
        </col>
    }
}
