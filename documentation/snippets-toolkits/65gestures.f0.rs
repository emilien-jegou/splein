// 65Gestures.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() -> impl IntoElement {
    let zoom = use_signal(1.0f32);
    let pan = use_signal(Point::ZERO);

    view! {
        <g on:pinch={move |p: &PinchInfo| {
            zoom.set(p.scale);                  // how far the contacts spread, since the start
            pan.update(|c| *c = Point::new(c.x + p.delta.x, c.y + p.delta.y));   // the centroid, per sample
        }} />
    }
}
