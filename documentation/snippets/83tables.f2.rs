// 83Tables.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

#[component]
pub fn Pg83_F2_Quadrants() -> impl IntoElement {
    let s = use_scroll(0.0);

    view! {
        <col w=1000.0 h=300.0>
            <row h=40.0>
                <g w=220.0 h=40.0 />
                <scroll axis="x" w=780.0 h=40.0 handle={s.clone()}>
                    <g w=1000.0 h=40.0 />
                </scroll>
            </row>
            <row h=260.0>
                <scroll axis="y" w=220.0 h=260.0 handle={s.clone()}>
                    <g w=220.0 h=300.0 />
                </scroll>
                <scroll axis="both" w=780.0 h=260.0 handle={s.clone()}>
                    <g w=1000.0 h=300.0 />
                </scroll>
            </row>
        </col>
    }
}
