// 30HotReload.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg30_F0_Page() -> impl IntoElement {
    // A hook: it lives in the instance's slot, not in the component body.
    let count = use_signal(0);

    view! {
        <col p=24 gap=8>
            // edit this text, save: the number keeps its value across the swap
            <text fs=18>{count.map(|n| format!("{n} — edit me and save"))}</text>
            <g px=12 py=6 rounded=6 fill="#2563eb"
               on:click={move |_| count.set(count.get() + 1)}>"+1"</g>
        </col>
    }
}
