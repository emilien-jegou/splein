// 06Anchors.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <g w=320 h=200 fill="#1C1C22" rounded=16>
                // in the flow: a child that needs a corner
                <g absolute anchor="top-left" m=12 w=24 h=24 fill="#FF8A00" rounded=6 />
        
                // centred, then biased: one-sided margins shift a centred box by half
                <g absolute anchor="center" mr=20 w=80 h=32 fill="#2A2A31" rounded=8 />
        
                // anchored to the window, not the parent — exempt from ancestor clips
                <g position="fixed" anchor="bottom-right" m=24 w=48 h=48 fill="#0F766E" rounded=24 />
            </g>
        </g>
    }
}
