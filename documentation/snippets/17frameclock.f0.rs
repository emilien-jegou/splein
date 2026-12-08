// 17FrameClock.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

#[component]
fn Pg17_F0_Counter() -> impl IntoElement {
    let clock = use_frame_clock();                          // Signal<f64>, animation time
    let sweep = clock.map(|t| (t / 2.0).fract() as f32);    // one sweep every 2 s
    view! {
        // `x` moves the box in paint, so the frame re-encodes and layout does not re-solve
        <g w=200 h=48 fill="#2A2A31" rounded=24 x={sweep.map(|p| p * 160.0)} />
    }
}
