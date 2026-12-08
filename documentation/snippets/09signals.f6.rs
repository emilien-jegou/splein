// 09Signals.mdx, fence 6 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg09_F6_InProps() -> impl IntoElement {
    let size = use_signal(48.0);

    view! {
        <col gap=8>
            <g w=size h=size />
            <row gap=8>
                <g on:click={move |_| size.increment()}>"bigger"</g>
                <g on:click={move |_| size.decrement()}>"smaller"</g>
            </row>
        </col>
    }
}
