// 18Shadows.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode::paint::props::*;

fn example() {
    let _ = {
    let toast: Shadow = shadow!("0pt 8pt 24pt #00000066");
    let stacked: Shadow = shadow!("0pt 2pt 4pt #00000033, 0pt 8pt 24pt");
    let lifted: Shadow = shadow!("8");
    };
}
