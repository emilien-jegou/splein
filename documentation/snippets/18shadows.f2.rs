// 18Shadows.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() {
    let _ = {
    let toast: Shadow = shadow!("0 8 24 #00000066");
    let stacked: Shadow = shadow!("0 2 4 #00000033, 0 8 24");
    let lifted: Shadow = shadow!("8");
    };
}
