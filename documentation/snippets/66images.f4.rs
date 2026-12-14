// 66Images.mdx, fence 4 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() -> impl IntoElement {
    view! {
        <g>
            <img src="./avatar.png" w=48 h=48 rounded=12 />                             // cropped corners
            <img src="./avatar.png" w=48 h=48 squircle=12 />                            // the iOS corner
            <img src="./avatar.png" w=48 h=48 shape="rounded 4pt 8pt 12pt 16pt" />              // four different ones
            <img src="./avatar.png" w=48 h=48 mask=Mask::new(MaskBox::new(24.0)) />     // a circle
            <img src="./avatar.png" shadow="0pt 4pt 8pt #00000055" clip=true />
        </g>
    }
}
