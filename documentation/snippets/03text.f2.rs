// 03Text.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg03_F2_Inked() -> impl IntoElement {
    let tint = use_signal(Color::hex(0x9CA3AF));

    view! {
        <col gap=4 text:color={move || tint.get()}
             if @hovered { text:color="#FFFFFF" }>
            <text color="red">"a grammar word"</text>
            <text color={move || tint.get()}>"a producer: the same slot, re-read"</text>
        </col>
    }
}
