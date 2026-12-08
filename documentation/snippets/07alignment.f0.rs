// 07Alignment.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
pub fn Pg07_F0_Toolbar() -> impl IntoElement {
    view! {
        <col gap=8>
            // `between` pushes the two children apart; `items="center"` keeps the
            // nested row on the bar's centre line rather than stretching it.
            <row justify="between" items="center" w="fill" px=16 h=56 fill="#1C1C22">
                <text fs=15 fw=600>"riode"</text>
                <row gap=8 items="center">
                    <g px=6 py=4 rounded=6 if @hovered { fill="#2A2A31" }>"docs"</g>
                    <g px=6 py=4 rounded=6 if @hovered { fill="#2A2A31" }>"blog"</g>
                </row>
            </row>
            // one child, both axes: `place` instead of `justify` + `items`
            <row place="center" w="fill" h=120 fill="#101014">
                <text fs=13>"empty state"</text>
            </row>
        </col>
    }
}
