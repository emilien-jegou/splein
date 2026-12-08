// 66Images.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <img src="icon.svg" w=16 h=16 fit="contain" tint={Color::hex(0x9CA3AF)} />
        </g>
    }
}
