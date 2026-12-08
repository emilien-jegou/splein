// 62FrameworkComparison.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg62_F0_Counter() -> impl IntoElement {
    let count = use_signal(0);   // hook storage: survives anything short of unmounting

    view! {
        <col gap=6>
            // `map` is the only reader: one derived value, one text run.
            <text fs=13>{count.map(|n| format!("clicks: {n}"))}</text>
            <g px=12 py=6 rounded=6 fill="#2563eb"
               on:click={move |_| count.set(count.get() + 1)}>
                "click"
            </g>
        </col>
    }
}
