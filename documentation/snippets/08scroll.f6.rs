// 08Scroll.mdx, fence 6 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <scroll axis="vertical">
                <col gap=16>
                    <g from="opacity 0 y 24" timeline="view entry 0% cover 40%" />
                    <g from="scale 0.96 opacity 0" timeline="view entry 15% contain 20%" />
                    <g>"this one just sits there"</g>
                </col>
            </scroll>
        </g>
    }
}
