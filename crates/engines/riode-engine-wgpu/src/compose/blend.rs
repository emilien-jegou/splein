// Responsibility: The blend library a composed group is wrapped in — the WGSL, and nothing else.

//! A group that lands or accumulates non-normally needs the separable and non-separable blend
//! functions in its own module, because WGSL has no library import. The text is therefore a
//! *composition* input, not a stage: it wraps a group whatever paint the group carries, and the
//! composer is the only thing that knows when to emit it.
//!
//! The `Blend` prop — the element-facing handle on a mode — stays in `riode-primitives`. This is
//! the source it composes against.

pub const BLEND_SEPARABLE_WGSL: &str = include_str!("blend/blend_separable.wgsl");
pub const BLEND_NONSEPARABLE_WGSL: &str = include_str!("blend/blend_nonseparable.wgsl");
pub const BLEND_DISPATCH_WGSL: &str = include_str!("blend/blend.wgsl");
pub const COMPOSITE_BLEND_WGSL: &str = include_str!("blend/composite_blend.wgsl");

/// The complete WGSL color blending function library.
pub const BLEND_LIBRARY_WGSL: &str = concat!(
    include_str!("blend/blend_separable.wgsl"),
    "\n",
    include_str!("blend/blend_nonseparable.wgsl"),
    "\n",
    include_str!("blend/blend.wgsl"),
);
