// Single responsibility: Crate root declaring the public domain module boundaries.

// Two unstable language features, for one property: a stored handler is a closure.
//
// `Handler<T>` and `Callback<T>` implement `Fn(&T) -> Propagation`, which is what lets an `on:`
// slot take a stored handler as the value it is — `on:click={state.on_close}` — instead of a bridge
// call. The alternative was measured and rejected: a parameter typed `impl Into<Handler<T>>` stops
// Rust from deducing a bare closure's signature, so `on:click={|_| ...}` would demand an annotation
// (see `roadmap/documentation.md`, "The handler slot"). Closure-trait impls are the only shape that
// leaves a closure a closure.
//
// Downstream crates need no gate: using a type that implements `Fn` is stable. Only the
// implementation lives behind the feature.
#![feature(fn_traits, unboxed_closures)]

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
