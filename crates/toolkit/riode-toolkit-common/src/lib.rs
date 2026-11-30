// Responsibility: Facade of riode-toolkit-common — shared plumbing every toolkit hook inherits.
//!
//! This crate holds the pieces no toolkit should reinvent, so the per-toolkit
//! hooks stay one shape across the family:
//!
//! - [`bridge::Bridge`]: the marshal from backend threads onto the reactive
//!   runtime thread, in order. Backends never touch signals directly.
//! - [`availability::Availability`]: the availability head every hook struct
//!   mixes in; commands no-op while `available` is false.
//! - [`poll::Poll`] / [`poll::PollWarden`]: refresh policy with observation
//!   counting — an unread poll hook costs nothing.
//! - [`error::HookError`]: the error vocabulary — errors are values on the
//!   hook (`last_error: Signal<Option<HookError>>`), never panics or logs.
//! - [`shared`]: values allocated once per runtime (a cache, a store, a pool)
//!   and reachable without a component scope, with [`shared::Reloadable`] for
//!   what must survive a hot reload.
//! - [`clock`]: the injectable clock, so a TTL test advances time instead of
//!   sleeping.
//! - [`equality`]: the comparison policy a projection uses before it wakes its
//!   observers.
//! - [`key`]: request identity plus the patterns an invalidation matches.
//! - [`cancel`]: the token that travels into backend work, so an abandoned
//!   request stops instead of being ignored.
//! - [`pump`]: the host's single drain for every bridge on a runtime.
//!
//! The crate is engine-agnostic by contract: it depends on `riode-core`
//! reactivity only, never on the engine, a renderer, or a platform crate. The
//! bridge's pump is a plain call, so a test or a standalone daemon pumps its
//! own bridge — which is what keeps every toolkit testable without the engine.

pub mod availability;
pub mod bridge;
pub mod cancel;
pub mod clock;
pub mod equality;
pub mod hook_state;
pub mod error;
pub mod key;
pub mod poll;
pub mod pump;
pub mod shared;
pub mod watch;

pub use availability::Availability;
pub use bridge::{Bridge, BridgeSender, WatcherId};
pub use cancel::{Cancel, Canceller};
pub use clock::{clock_of, set_clock, Clock, ClockSlot, ManualClock, SystemClock};
pub use equality::{set_eq, Equality, Same};
pub use hook_state::{use_cell, use_interval_once, use_runtime};
pub use error::{HookError, HookResult};
pub use key::{fingerprint_of, All, Exact, Key, KeyPattern, Pat};
pub use poll::{Poll, PollLease, PollWarden};
pub use pump::{pump_all, PumpId};
pub use shared::{carry_over, Runtime, Shared};
pub use watch::MtimeWatch;
