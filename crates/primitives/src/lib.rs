// Responsibility: The built-in vocabulary — the tags and their props, the paint stages, the input
// behaviour and the shapes — as one crate, because a caller writes them together.

#![allow(missing_docs)]

//! The one vocabulary crate.
//!
//! Two halves live here and always did conceptually: the *tags* (`<g>`, `<col>`, `<scroll>`,
//! `<text>`, `<img>`, `<svg>`, `<vec>`) with the props a view states on them, and the *paint
//! stages* and value types those props lower to. They lived in two runtime crates — `riode-elements`
//! and `riode-primitives` — only because a proc-macro crate cannot depend on the crate it generates
//! for: a reason satisfied per side, inside `-macros` and `macro-support`, which never needed two
//! runtime crates (`roadmap/crate.md`, C1).
//!
//! What the split cost, visibly: the doubled path `riode_primitives::primitives::fill::Gradient`,
//! emitted into a *caller's* code by this crate's own macro, and two crates taking each other as a
//! dev-dependency so each could spell a tag in its tests.
//!
//! Module layout follows the two halves: `foundation`, `primitives`, `props` and `effect` are the
//! paint side; `group`, `text`, `scroll`, `image`, `svg`, `vector` are the tag side.

/// Hidden support items referenced by exported macros.
///
/// A `macro_rules` in this crate spells `$crate::__private::…`, so these must resolve where the
/// macro is *defined*, not only where a caller writes it.
#[doc(hidden)]
pub mod __private {
    /// Reactive property wrapper used by primitive-owned shorthand macros.
    #[doc(hidden)]
    pub use riode_core::reactive::prop::Prop;
    #[doc(hidden)]
    pub use crate::__riode_define_blend_prop as define_blend_prop;
    #[doc(hidden)]
    pub use crate::__riode_define_color_prop as define_color_prop;
    #[doc(hidden)]
    pub use riode_primitives_macros::parse_prop;
}

pub mod foundation;
pub mod primitives;
pub mod props;
// The one import a peer crate writes: the tags, their values and their builders. `riode::prelude`
// is this plus the engine's; `roadmap/crate.md` C9 keeps the three rungs' preludes additive.
pub mod prelude;

pub mod config;
// The tag families, one feature each, named for the tag (`roadmap/crate.md`, C9). Off, the tag is
// gone rather than stubbed: `<field>` is a text-input box, and a build that draws no form has no
// reason to carry one. `scroll` is the one split — see `scroll/mod.rs`: `<g>`'s axis model is a
// property of the box and always compiles, the `<scroll>` component is the feature.
#[cfg(feature = "field")]
pub mod field;
#[cfg(feature = "input")]
pub mod input;
pub mod drag_spec;
pub mod drag_value;
pub mod gesture;
// Before `group`: the shared prop macros (`enum_prop!`) that group's syntax files spell through
// must be defined first — `macro_rules` resolve in declaration order.
#[doc(hidden)]
pub mod property_syntax;
pub mod group;
pub mod node;
pub mod plane;
pub mod image;
pub mod scroll;
#[cfg(feature = "svg")]
pub mod svg;
#[cfg(all(test, feature = "svg"))]
#[path = "svg_tests.rs"]
mod svg_tests;
#[cfg(feature = "vec")]
pub mod vector;
#[cfg(feature = "video")]
pub mod video;
#[cfg(feature = "vec")]
#[path = "vector_anim.rs"]
pub mod vector_anim;
#[cfg(all(test, feature = "vec"))]
#[path = "vector_anim_tests.rs"]
mod vector_anim_tests;
pub mod text;

pub use riode_primitives_macros::view;

pub use crate::primitives::*;
pub use drag_spec::DragSpec;
pub use drag_value::{DragAxis, DragValue};
pub use gesture::{use_gesture, Drag};
pub use group as g;
pub use __riode_g_props as g_props;
pub use group::{col, group, row, GroupElement};
pub use image as img;
#[cfg(feature = "vec")]
pub use vector as vec;
// The video seam, unchanged: `use_video` is the hook, `VideoPlayer` the handle, and `media` the
// decoder contract an app installs its backend through. One edge, so a peer crate that cannot decode
// still compiles a view that names a clip.
#[cfg(feature = "video")]
pub use riode_media as media;
#[cfg(feature = "video")]
pub use riode_media::{use_video, VideoError, VideoPlayer, VideoSource};
pub use text::text;
