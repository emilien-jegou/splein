// Responsibility: Facade of riode-toolkit-util — the small hooks every shell duplicates.

//! No backend, no threads, no policy: pure reactivity over what `riode-core`
//! already provides. The crate exists because these ten-liners are otherwise
//! reimplemented in every widget, and because `use_debounced` is what the
//! storage write-behind and the query key-change path both need.
//!
//! - [`containers`]: toggle, counter, map, set, list — a signal plus methods.
//! - [`remembered`]: the previous value, "am I mounted", and N-input derivations.
//! - [`timed`]: debounce, throttle, countdown, stopwatch, gated interval — all
//!   reading the injected [`riode_toolkit_common::Clock`], so tests never sleep.
//!
//! Refused on purpose: `use_memo(f, deps)` (a dependency array restates what
//! `Computed` already tracks), and any storage-backed hook — that is
//! `riode-toolkit-store`, and it must not hide in the bag of tricks.

pub mod containers;
pub mod remembered;
pub mod timed;

pub use containers::{use_counter, use_list, use_map, use_set, use_toggle, Counter, List, Map, Set};
pub use remembered::{use_computed, use_derived, use_mounted, use_previous};
pub use timed::{
    use_countdown, use_debounced, use_interval_when, use_idle, use_stopwatch, use_throttled,
    Countdown, Stopwatch,
};
