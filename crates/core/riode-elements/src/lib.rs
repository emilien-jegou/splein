// Responsibility: Keeps the `riode_elements` crate name alive as a re-export of `riode-primitives`,
// so the merge landed without touching a call site.

//! The retired name, kept as a door onto [`riode_primitives`].
//!
//! `riode-elements` and `riode-primitives` were one vocabulary cut in two by a macro constraint that
//! did not need a runtime split (`roadmap/crate.md`, C1). The code moved; this crate is what remains,
//! and it exists so the tree keeps compiling while the call sites move in a separate commit — a
//! rename that also moves code is a diff nobody can review.
//!
//! Everything here is a re-export, and it is a glob on purpose. A named list would have to be kept in
//! step with `riode-primitives` by hand, and the failure mode is silent: a name the list forgot is a
//! call site that stops compiling only when someone writes it. The glob also carries the macro
//! namespace, which is where `#[macro_export]` puts `__riode_text_fw_prop` and the rest.
//!
//! Nothing may be *defined* here. A definition would be a second owner for a name `riode-primitives`
//! already answers, which is the one thing this crate exists not to become.

pub use riode_primitives::*;
