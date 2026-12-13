// Responsibility: The composed field boxes over the editable text run — `Input` and `TextArea`.

//! The box over the editable run (T4.2): one wrapper, two thin components.
//!
//! The hard part — typing, caret, selection, IME — already lives in the editable
//! [`super::text`] run, which mutates its own content and reports through `on_input`. This layer
//! adds only the box around it: a placeholder, a focus ring, and pass-through defaults.
//!
//! What the layer deliberately does *not* do: no `on_change` (the run's callback is `on_input` and
//! is forwarded verbatim), no value/`on_input` split (the run owns the string; the caller observes),
//! no validation, no label wrapper.
//!
//! It was `riode-widgets`, a crate nothing in the workspace depended on — which is why folding it
//! here costs nothing and makes it ship or not ship visibly (`roadmap/crate.md`, C4).

mod defaults;
mod boxes;
pub mod input;
pub mod text_area;

pub use defaults::{ACCENT, FOCUS_RING_WIDTH, PLACEHOLDER_MUTED};
pub use input::{Input, InputProps};
pub use text_area::{TextArea, TextAreaProps};
