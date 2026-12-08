// 68Devtools.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[axes]
pub struct Pg68_F2_PanelAxes {
    #[axe(default = false)]
    open: bool,      // a declared fallback, published by the body
    hovered: bool,   // the engine's bit, exposed from the box the group binds
    selected: bool,  // nothing feeds it
}
