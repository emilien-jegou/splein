// 06Anchors.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    let save = use_ref();
    view! {
        <g w=400 h=200>
            <g absolute left=16 top=16 w=120 h=36 rounded=8 fill="#2563eb" />

            <g absolute center-x=200 bottom=16 w=48 h=48 rounded=24 fill="#0F766E" />

            // this box claims the handle the next one reads
            <g bind-ref={save.clone()} absolute left=16 top=64 w=80 h=32 rounded=8 fill="#FF8A00" />

            // the same row, eight pixels past the save button's trailing edge
            <g absolute left={save.right() + 8.0} top={save.top()} w=32 h=32 rounded=6 fill="#52525B" />
        </g>
    }
}
