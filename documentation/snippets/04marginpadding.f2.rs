// 04MarginPadding.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() {
    let _ = {
    let card = Padding::from("10pt 20pt");      // vertical 10, horizontal 20 — rank axis
    let page = Margin::from("8pt 16pt 24pt 32pt");  // top right bottom left — rank sides
    };
}
