// 06Anchors.mdx, fence 3 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    let panel = use_ref();
    let trigger = use_ref();
    view! {
        <g w="fill" h=400>
            <g bind-ref={panel.clone()} absolute left=32 top=32 w=200 h=120 rounded=12 fill="#1C1C22" />

            <g bind-ref={trigger.clone()} absolute left=120 top=200 w=120 h=36 rounded=8 fill="#2563eb" />

            // follows the button, and slides back inside the window near the edge
            <g position="fixed" left={trigger.left()} top={trigger.bottom() + 8.0}
               within={Boundary::WINDOW} w=240 h=96 rounded=8 fill="#2A2A31" />

            // a region can be another box: this label cannot leave the panel
            <g position="fixed" left={panel.right() + 200.0} top={panel.top()}
               within={panel} w=64 h=24 rounded=6 fill="#FF8A00" />
        </g>
    }
}
