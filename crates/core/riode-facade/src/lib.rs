pub use riode_core::*;
// NOTE: `text` is deliberately NOT re-exported at the facade root: `riode::text`
// must be `riode_core::text` (the engine text module — `TextContext`, `PreShapedText`,
// what the macros and engines address absolutely). The element tag module lives in the
// prelude (`pub use riode_elements::text`), which is what `view!` lowering resolves
// `text::build()` against at the call site.
pub use riode_elements::{g, group, image, img, svg};
pub use riode_elements_macros::bake_src;

pub mod dsl {
    pub use riode_core::dsl::*;
    pub use riode_elements::group::GroupElement;
}

pub mod prelude;
