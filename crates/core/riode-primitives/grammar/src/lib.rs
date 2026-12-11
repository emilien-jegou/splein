// Responsibility: The grammar families the paint vocabulary owns — fill, shadow, stroke, mask,
// filter, drag — parsed once here for both consumers.

//! The spelling families `riode-primitives` trades in.
//!
//! `riode-grammar` is the kit every grammar shares: tokens with their byte offsets, numbers,
//! durations, colour, `transition`, the namespace split. This crate is the half the *paint*
//! vocabulary owns — the six families whose value types live in `riode-primitives`, so the crate
//! that resolves them is the crate that should be able to grow them. Adding a `hue-rotate` to
//! `filter` is then an edit to the filter's own crate, not to a rung that only reads it.
//!
//! The split rule is the value type's owner, not the syntax's shape: `geometry` and `sizing` parse
//! into core's `Transform` and `Size`, so they stay in `riode-grammar`; `drag` parses into
//! `DragSpec`, which is `riode-primitives`', and rides here because the family was already the paint
//! group's (`roadmap/crate.md`, C3).
//!
//! Two consumers, one parser: a proc-macro crate cannot depend on the runtime crate it generates
//! for, so a spelling lives in a library both can link. The consumers are `riode-primitives`' own
//! `FromStr` twins and `riode-primitives-macros`' `value_parser`, which renders the same [`Spec`] as
//! tokens while the caller compiles.
//!
//! [`Spec`]: paint::Material

pub mod drag;
pub mod filter;
pub mod mask;
pub mod paint;
pub mod shadow;
pub mod stroke;
