// 04MarginPadding.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() {
    let _ = {
    let card = Padding::from("10 20");      // vertical 10, horizontal 20 — rank axis
    let page = Margin::from("8 16 24 32");  // top right bottom left — rank sides
    };
}
