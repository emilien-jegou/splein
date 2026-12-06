// Responsibility: Facade of riode-toolkit-util — the small hooks every shell duplicates.

//! No backend, no threads, no policy, no filesystem: pure reactivity over what
//! `riode-core` already provides. Where a shell's directories live is
//! `riode-toolkit-store`'s answer — a second XDG resolver here would be a second
//! layout, and the one that drifted would be the one nobody looked at. The crate exists because these ten-liners are otherwise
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
//!
//! The bag of tricks, as a widget reaches for it:
//!
//! ```rust
//! # use std::cell::RefCell;
//! # use std::rc::Rc;
//! # use riode_core::reactive::hooks::Cx;
//! # use riode_core::reactive::{ambient_guard, ReactiveRuntime};
//! use riode_toolkit_util::{use_counter, use_list, use_previous, use_toggle};
//! # let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
//! # let _ambient = ambient_guard(&runtime);
//! # let cx = Cx::new(Rc::clone(&runtime));
//! # cx.enter_keyed("demo", || {
//! let counter = use_counter(0);
//! counter.increment();
//! counter.get();                                 // 1
//!
//! let light = use_toggle(false);
//! light.set(true);
//!
//! let rows = use_list::<String>();
//! rows.push("first".to_string());
//! rows.get();                                    // ["first"]
//!
//! let before = use_previous(&counter.signal());   // None on the first build
//! # assert_eq!(counter.get(), 1);
//! # assert_eq!(before, None);
//! # assert_eq!(rows.get(), vec!["first".to_string()]);
//! # });
//! ```

/// The `containers` module.
pub mod containers;
/// The `hooks` module.
pub mod hooks;
/// The `interop` module.
pub mod interop;
/// The `remembered` module.
pub mod remembered;
/// The `timed` module.
pub mod timed;

pub use containers::{use_counter, use_list, use_map, use_set, use_toggle, Counter, List, Map, Set};
pub use hooks::{use_async, Async};
pub use interop::AsyncLanding;
pub use remembered::{use_computed, use_derived, use_mounted, use_previous};
pub use timed::{
    use_countdown, use_debounced, use_interval_when, use_idle, use_stopwatch, use_throttled,
    Countdown, Stopwatch,
};
