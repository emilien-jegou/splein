// 15PressFeedback.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

#[component]
pub fn Pg15_F1_PressCounter() -> impl IntoElement {
    let presses = use_signal(0);

    view! {
        <col gap=12 place="center" w="fill" h=200>
            <g px=16 py=10 rounded=10 fill="#2563eb" shadow="0pt 2pt 0pt #1e40af"
               if @hovered { fill="#3b82f6" }
               if @pressed { fill="#1d4ed8" y=1 }
               on:click={move |_| presses.set(presses.get() + 1)}>
                {presses.map(|n| format!("pressed {n} times"))}
            </g>
        </col>
    }
}
