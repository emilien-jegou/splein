// Single responsibility: Crate root declaring the public domain module boundaries.

pub mod a11y;
pub mod anim;
pub mod app;
#[doc(hidden)]
pub mod __contract;
pub mod dev;
pub mod dsl;
pub mod event;
pub mod foundation;
#[cfg(feature = "hot-reload")]
pub mod hot_reload;
pub mod input;
pub mod layout;
pub mod pipeline;
pub mod prelude;
pub mod reactive;
pub mod render;
pub mod runtime;
pub mod scene;
pub mod tree;
