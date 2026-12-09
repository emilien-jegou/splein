// 07Alignment.mdx, fence 1 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() {
    let _ = {
    let hand: CursorIcon = CursorIcon::Grab;
    let column: ScrollAxis = ScrollAxis::Vertical;
    let centered: Alignment = Alignment::Center;
    let wide: Size = sizing!("50%");        // a unit grammar: worth a macro
    };
}
