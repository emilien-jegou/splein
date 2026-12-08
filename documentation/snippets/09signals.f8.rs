// 09Signals.mdx, fence 8 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg09_F8_Combined() -> impl IntoElement {
    let width = use_signal(3);
    let height = use_signal(4);
    let area = width.combine(height, |w, h| w * h);

    view! {
        <col gap=8>
            "{width} by {height} is {area}"
            <g on:click={move |_| width.increment()}>"wider"</g>
        </col>
    }
}
