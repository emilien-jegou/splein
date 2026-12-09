// 10Transitions.mdx, fence 8 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() {
    let _ = {
    // Once, in setup: every box in the app glides when layout moves it.
    riode::anim::config::set_layout_motion(true);
    };
}
