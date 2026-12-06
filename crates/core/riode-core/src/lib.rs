// Single responsibility: Crate root declaring the public domain module boundaries.

pub mod a11y;
pub mod anim;
pub mod app;
mod contract;
pub use contract::__contract;
pub mod dev;
pub mod dsl;
pub mod event;
pub mod foundation;
pub mod hot_reload;
pub mod input;
pub mod internal;
pub mod layout;
pub mod pipeline;
pub mod prelude;
pub mod reactive;
pub mod render;
pub mod runtime;
pub mod scene;
pub mod tree;
