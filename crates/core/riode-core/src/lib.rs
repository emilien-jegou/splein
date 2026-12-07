// Single responsibility: Crate root declaring the public domain module boundaries.

pub mod a11y;
pub mod anim;
pub mod app;
#[doc(hidden)]
pub mod __contract;
pub mod dev;
pub mod dsl;
// `event`, `layout` and `pipeline` are the frame's own passes: nothing outside
// this crate names them, so they are crate-private and the only event name an
// app writes is the one the prelude re-exports (`EventStream`). See
// `roadmap/audit.md` H4 — the facade's enumerated contract is the other half.
pub(crate) mod event;
pub mod foundation;
#[cfg(feature = "hot-reload")]
pub mod hot_reload;
pub mod input;
pub mod layout;
pub(crate) mod pipeline;
pub mod prelude;
pub mod reactive;
pub mod render;
pub mod runtime;
pub mod scene;
pub mod tree;
