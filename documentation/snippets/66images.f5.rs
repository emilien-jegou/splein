// 66Images.mdx, fence 5 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g w=48 h=48 rounded=12>                    // the box paints round, the picture overflows it
                <img src="./avatar.png" />
            </g>
        
            <img src="./avatar.png" w=48 h=48 rounded=12 />   // the picture is the thing that is round
        </g>
    }
}
