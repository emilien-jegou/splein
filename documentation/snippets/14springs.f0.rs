// 14Springs.mdx, fence 0 — compiled by `scripts/doc-snippets.py`.
use riode::prelude::*;
use riode_primitives::props::*;

fn example() {
    let _ = {
    Spring::snappy();                     // 400 / 34 / 1 — the default feel, a slight overshoot
    Spring::bouncy();                     // 250 / 14 / 1 — a pronounced one
    Spring::smooth();                     // 180 / 30 / 1 — overdamped: never crosses its target
    Spring::new(400.0, 34.0, 1.0);        // stiffness, damping, mass
    Spring::snappy().with_velocity(2.0);  // seed the launch velocity, in px/s
    Spring::snappy().damping_ratio();     // 0.85 — how you read a spring you were handed
    };
}
