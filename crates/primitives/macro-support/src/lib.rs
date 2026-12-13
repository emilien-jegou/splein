// Responsibility: Token-level utilities the element proc macros share — hole scanning and runtime-path
// resolution — as one plain library.

//! Two proc-macro crates now read these, and a proc-macro crate cannot export anything but macro
//! entry points: a function meant to be *called* by another proc macro has to live in a normal
//! library. That is the whole reason this crate exists, and the reason it is small.
//!
//! What belongs here is what both halves need and neither owns:
//!
//! - [`holes`] — the brace scanner. `view!`'s text interpolation and the `{expr}` holes in grammar
//!   values are the same grammar of braces, and two scanners would be two answers to `{{`.
//! - [`runtime_paths`] — `::riode` versus `::riode_primitives`, resolved from the caller's manifest, and
//!   the rewrite that every emitted token stream passes through.
//!
//! What used to be here and is now its own crate: the attribute table (`riode-vocabulary`). It is
//! the DSL's *declaration* rather than a macro convenience — an editor reads it too — and an editor
//! has no business linking a proc-macro toolchain to answer what `gap` lowers to.

pub mod holes;
pub mod runtime_paths;
