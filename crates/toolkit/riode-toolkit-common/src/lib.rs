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
//! - [`subscription`]: the lease on a registered pump — `Drop` releases, so no
//!   call site can forget to unregister.
//! - [`spawn`]: the injectable child-process spawner, so no test depends on an
//!   installed binary.
//! - [`executor`]: the one door to a background job — a bounded queue, a refusal
//!   the caller can report, and a slot a test gates.
//! - [`answer`]: a question asked off the reactive thread, answered once onto a
//!   signal by the host's pump, with a registration that ends with the answer.
//! - [`latest`]: a last-write-wins value with at most one job draining it, so a
//!   slider drag is one submission instead of one per pixel.
//! - [`counter`]: a tally whose acquisition is checked and whose release is
//!   floored, plus the two arithmetic shapes that must not panic.
//!
//! The crate is engine-agnostic by contract: it depends on `riode-core`
//! reactivity only, never on the engine, a renderer, or a platform crate. The
//! bridge's pump is a plain call, so a test or a standalone daemon pumps its
//! own bridge — which is what keeps every toolkit testable without the engine.

/// A question asked off the reactive thread, answered once onto a signal.
pub mod answer;
/// Whether the backing service is present and synced.
pub mod availability;
/// A bounded inbox between a backend thread and the pump.
pub mod backlog;
/// The one door for text whose size a peer chose.
pub mod bounded;
/// The `bridge` module.
pub mod bridge;
/// The `cancel` module.
pub mod cancel;
/// The `clock` module.
pub mod clock;
/// A count that cannot wrap, and the arithmetic that must not panic.
pub mod counter;
/// The `equality` module.
pub mod equality;
/// The one door to a background job: a bounded worker pool, per runtime.
pub mod executor;
/// The `hook_state` module.
pub mod hook_state;
/// The `error` module.
pub mod error;
/// The `key` module.
pub mod key;
/// A last-write-wins value with at most one job draining it.
pub mod latest;
/// The `poll` module.
pub mod poll;
/// The `pump` module.
pub mod pump;
/// The `shared` module.
pub mod shared;
/// The `spawn` module.
pub mod spawn;
/// The lease on a registered pump.
pub mod subscription;
pub mod ticket;
/// The `watch` module.
pub mod watch;

pub use answer::ask;
pub use availability::Availability;
pub use backlog::Backlog;
pub use bounded::{
    push_capped, read_capped_to_string, read_record, Feed, ReadError, ReadLimits, Record,
};
pub use bridge::{Bridge, BridgeSender, WatcherId};
pub use cancel::{Cancel, Canceller, Waiter};
pub use clock::{clock_of, set_clock, Clock, ClockSlot, ManualClock, SystemClock};
pub use counter::{instant_after, saturating_between, Counter, Permit};
pub use spawn::{
    set_spawner, spawner_of, ChildProcess, ScriptedChild, ScriptedSpawner, SpawnSlot, Spawner,
    SystemSpawner,
};
pub use equality::{set_eq, Equality, Same};
pub use executor::{
    executor_of, set_executor, Executor, ExecutorError, ExecutorSlot,
};
pub use hook_state::{use_cell, use_interval_once, use_runtime};
pub use error::{HookError, HookResult};
pub use key::{fingerprint_of, All, Exact, Key, KeyPattern, Pat};
pub use latest::Latest;
pub use poll::{Poll, PollLease, PollWarden};
pub use pump::pump_all;
pub use shared::{carry_over, Runtime, Shared};
pub use subscription::Subscription;
pub use ticket::ApplyTicket;
pub use watch::MtimeWatch;
