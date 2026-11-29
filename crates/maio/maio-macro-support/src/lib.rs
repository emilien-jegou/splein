// Responsibility: Expansion-time asset resolution, source probing, and journal scheduling as a plain library.

//! Expansion-time half of the `maio` macro layer.
//!
//! Deliberately free of `proc_macro` API surface: a proc-macro crate cannot
//! export anything but macros, so every consumer's proc-macro crate calls these
//! functions and owns the parts only it can do — spans, warnings, and
//! `proc_macro::tracked` build-dependency registration.

pub mod dimension;
pub mod register;
pub mod source;
pub mod task_spec;
pub mod workspace;

pub use dimension::{fit_within, MAX_TEXTURE_EDGE};
pub use register::{register_task, RegisterError, Registration};
pub use source::{read_asset, ReadAsset};
pub use task_spec::expand_task_spec;
pub use workspace::{resolve_asset, SourcePath, UnresolvedAsset};
