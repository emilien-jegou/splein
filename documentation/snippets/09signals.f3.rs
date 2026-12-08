// 09Signals.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg09_F3_Writing() -> impl IntoElement {
    let count = use_signal(0);
    let name = use_signal(String::from("riode"));
    let open = use_signal(false);

    view! {
        <col gap=8>
            <g on:click={move |_| count.set(0)}>"reset"</g>
            <g on:click={move |_| count.update(|n| *n += 10)}>"+10"</g>
            <g on:click={move |_| name.set(name.get().to_uppercase())}>
                {name.map(|n| n.to_uppercase())}
            </g>
            <g on:click={move |_| open.toggle()}>"{open}"</g>
        </col>
    }
}
