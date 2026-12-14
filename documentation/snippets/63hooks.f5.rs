// 63Hooks.mdx, fence 5 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    let count = use_signal(0);
    view! {
        <g on:click={move |_| count.set(count.get() + 1)}>"count"</g>   // always current
    }
}
