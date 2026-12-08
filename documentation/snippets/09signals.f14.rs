// 09Signals.mdx, fence 14 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg09_F14_Basket() -> impl IntoElement {
    let apples = use_signal(0);
    let pears = use_signal(0);
    let total = apples.combine(pears, |a, p| a + p);
    let label = total.map(|n| match n {
        0 => String::from("nothing yet"),
        1 => String::from("one fruit"),
        n => format!("{n} fruits"),
    });

    view! {
        <col gap=8>
            "{label}"
            <row gap=8>
                <g on:click={move |_| apples.increment()}>"apple"</g>
                <g on:click={move |_| pears.increment()}>"pear"</g>
                <g on:click={move |_| {
                    apples.set(0);
                    pears.set(0);
                }}>
                    "clear"
                </g>
            </row>
        </col>
    }
}
