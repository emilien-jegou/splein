// 16DragReorder.mdx, fence 2 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    let spec = DragSpec::default()
        .axis(DragAxis::Y)
        .snap([0.0, 110.0, 220.0])
        .bounds(0.0, 220.0)
        .momentum();
    view! {
        <g drag=spec w=80 h=36 />
    }
}
