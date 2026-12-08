// 38Components.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg38_F3_Row(id: u32, title: String) -> impl IntoElement {
    let done = use_signal(false);       // fresh per mounted row
    view! {
        <row gap=8 on:click={move |_| done.toggle()}>
            {done.map(|d| if d { "☑" } else { "☐" })}
            {title}
        </row>
    }
}
