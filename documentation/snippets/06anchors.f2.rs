// 06Anchors.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    let trigger = use_ref();
    view! {
        <g w=400 h=200>
            <g bind-ref={trigger.clone()} absolute left=40 top=100 w=40 h=20 rounded=6 fill="#2563eb" />

            // directly under the button, starting at its leading edge
            <g absolute left={trigger.left()} top={trigger.bottom() + 8.0} w=40 h=64
               rounded=8 fill="#1C1C22" />
        </g>
    }
}
