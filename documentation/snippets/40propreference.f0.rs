// 40PropReference.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    view! {
        <g w=320 h=200                      // size: number, "fill", "fit", "fold", "50%"
           p=16 px=20                       // padding, then the horizontal override
           m=8                              // margin
           fill=0x1C1C22                    // paint: colour, gradient, Paint::…
           rounded=16                       // one radius; four corners are shape="rounded a b c d"
           stroke=(1.0, Color::hex(0x33333A))
           shadow=Shadow::elevation(8.0)    // an elevation shadow reads the declared light
           clip=true                        // clip children to this box
           opacity=0.96
           z=1>
            "panel"
        </g>
    }
}
