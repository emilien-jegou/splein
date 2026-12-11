// Responsibility: The text layer of the build-time grammars — each grammar parsed once into a
// `Spec` that a proc macro renders as tokens and core renders as a value.

//! The one implementation of every grammar both a `view!` attribute and a Rust
//! call site need.
//!
//! A grammar is written once, here, and has two consumers:
//!
//! - `riode-elements-macros` renders a [`Spec`] as tokens during expansion, so
//!   `transition!("spring:bouncy")` is checked while the caller compiles.
//! - `riode-core` renders the same [`Spec`] as a value, so
//!   `Transition::from_str("spring:bouncy")` is the same answer for data that
//!   only exists at run time.
//!
//! Neither consumer can own the parser: core cannot emit tokens (it does not
//! link `syn`), and the macro crate cannot depend on core. This crate names no
//! type of either, which is what keeps the dependency graph acyclic.
//!
//! The kit is [`text`]: tokens with their byte offsets, numbers, durations,
//! `key=value` pairs, comma lists and keyword normalization. A grammar adds its
//! vocabulary and its resolution rules; it never re-does the splitting.
//!
//! [`timeline`]'s words are geometry-free by design: the parser answers *which phases* and *how
//! far into them*, and core resolves that band against a box it has measured.
//!
//! [`namespace`] rides the same reason without being a grammar: an attribute's
//! `namespace:member` split is one rule the element path and the component path
//! both need, so it lives where both can link it.
//!
//! [`Spec`]: transition::Spec

pub mod box_spacing;
pub mod colour;
pub mod drag;
pub mod error;
pub mod filter;
pub mod finite;
pub mod gap;
pub mod geometry;
pub mod grid;
pub mod mask;
pub mod namespace;
pub mod paint;
pub mod place;
pub mod phases;
pub mod shadow;
pub mod sizing;
pub mod spelling;
pub mod stroke;
pub mod text;
pub mod timeline;
pub mod transition;

pub use error::{Error, Result};
pub use finite::Finite;
