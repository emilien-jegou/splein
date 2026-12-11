// Responsibility: Token-level utilities the element proc macros share — hole scanning, runtime-path
// resolution, and the attribute table's answers — as one plain library.

//! Two proc-macro crates now read these, and a proc-macro crate cannot export anything but macro
//! entry points: a function meant to be *called* by another proc macro has to live in a normal
//! library. That is the whole reason this crate exists, and the reason it is small.
//!
//! What belongs here is what both halves need and neither owns:
//!
//! - [`holes`] — the brace scanner. `view!`'s text interpolation and the `{expr}` holes in grammar
//!   values are the same grammar of braces, and two scanners would be two answers to `{{`.
//! - [`runtime_paths`] — `::riode` versus `::riode_elements`, resolved from the caller's manifest, and
//!   the rewrite that every emitted token stream passes through.
//! - [`schema`] — the attribute table's lookups: is this a builtin, which grammar does this literal
//!   lower through, what does `on:` mean. The table itself is `riode-attribute-schema`'s.

pub mod holes;
pub mod runtime_paths;
pub mod schema;
