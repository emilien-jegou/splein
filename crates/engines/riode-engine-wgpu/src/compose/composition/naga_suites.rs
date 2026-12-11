// Responsibility: One home for the per-stage WGSL validation suites.

//! Each suite composes one stage's WGSL through the real composer and validates it with naga, so a
//! field renamed in a shader is a failing test rather than an invisible pixel. They live together
//! because they share one thing — a `super::super` path back to the composer — and because
//! `composition.rs` has a line budget that six two-line declarations eat a quarter of.

#[path = "lane_naga_tests.rs"]
mod lane;

#[path = "mask_naga_tests.rs"]
mod mask;

#[path = "outset_naga_tests.rs"]
mod outset;

#[path = "solid_naga_tests.rs"]
mod solid;

#[path = "gradient_naga_tests.rs"]
mod gradient;

#[path = "props_naga_tests.rs"]
mod props;
