// Responsibility: Keeps the `riode_input` crate name alive as a re-export of
// `riode_primitives::input`, so the merge landed without touching a call site.

//! The retired name, kept as a door onto [`riode_primitives::input`].
//!
//! Focus ownership, tab order and key routing are the vocabulary's own layer — a tab stop is a key,
//! a policy and an `ElementRef`, and every one of those is `riode-primitives`' — so the crate
//! dissolved into it (`roadmap/crate.md`, C1). This is the name, not the code.

pub use riode_primitives::input::*;

// A `#[component]` emits its `{Name}_attr` dispatcher at the crate root of the crate that declares
// it, so the two components that used to live here now export theirs from `riode-primitives`. Named
// here for the same reason the rest of the door exists: a caller that still says `riode_input::`.
pub use riode_primitives::{FocusScope_attr, Focusable_attr};
