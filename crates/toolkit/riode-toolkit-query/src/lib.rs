// Responsibility: Facade of riode-toolkit-query — the keyed request cache and its handles.

//! `use_async` is fire-once: no key, no cache, no sharing between call sites, no
//! stale policy, no refetch, no retry, no dedupe, no invalidation. This is that
//! missing half.
//!
//! - [`use_query`]: a keyed read. Two call sites with an equal key read the same
//!   signals, so the second costs nothing.
//! - [`Query`]: the handle — `data`, `status`, `fetching`, `stale`, `error`,
//!   `updated_at`, plus `refetch`, `cancel` and `select`.
//! - [`use_mutation`]: a write, serialized per mutation, with its state exposed.
//! - [`use_query_client`]: the imperative face — `invalidate`, `set_data`,
//!   `get_data`, `is_fetching`, `remove`, `keys`.
//! - [`EntryRead`]: what `find` answers with — a read view of one cached entry.
//!   The entry's signals are the cache's to write, so a caller is handed
//!   `SignalRead` and `set_data` is the only way in.
//! - [`Retry`] / [`Backoff`]: the retry policy, computed against the injected
//!   clock at spawn time.
//!
//! Why five signals rather than one `Signal<QueryState<T>>`: with one value, a
//! component watching `fetching` would wake on every data write, and a loop
//! over `data` would rebuild because a spinner started. Fine-grained reads are
//! what this framework is for.
//!
//! Deferred, named so it is not quietly assumed: `gc_after` (unobserved entries
//! live until the process ends), `use_infinite_query`, `use_queries`, the
//! persistence adapter, and refetch-on-focus/reconnect/interval policies. Each
//! is specced in `docs/research/desired-more-toolkit-api.md` §4, and its remaining work is
//! `roadmap/toolkit.md`.
//!
//! ```rust,no_run
//! # use std::cell::RefCell;
//! # use std::rc::Rc;
//! # use riode_core::reactive::hooks::Cx;
//! # use riode_core::reactive::{ambient_guard, ReactiveRuntime};
//! use std::time::Duration;
//! use riode_toolkit_common::HookError;
//! use riode_toolkit_query::use_query;
//! # let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
//! # let _ambient = ambient_guard(&runtime);
//! # let cx = Cx::new(Rc::clone(&runtime));
//! # cx.enter_keyed("status", || {
//! let unread = use_query("mail.unread")
//!     .fetch(|_key, _cancel| Ok::<u32, HookError>(3))
//!     .stale_after(Duration::from_secs(30))
//!     .call();
//!
//! unread.data.get();          // Option<u32>, kept across a failed refetch
//! unread.status.get();        // Pending | Success | Error | Idle
//! unread.fetching.get();      // a spinner that never wakes on a data write
//! unread.refetch();           // ignoring `stale_after`
//! # });
//! ```

/// The `client` module.
pub mod client;
/// The `entry` module.
pub mod entry;
mod flight;
/// The `infinite` module.
pub mod infinite;
/// The `persist` module.
pub mod persist;
/// The `policy` module.
pub mod policy;
/// The `mutation` module.
pub mod mutation;
/// The `queries` module.
pub mod queries;
/// The `query` module.
pub mod query;
/// The `retry` module.
pub mod retry;
/// The `status` module.
pub mod status;

pub use client::{query_client_of, use_query_client, QueryClient};
pub use entry::EntryRead;
pub use infinite::{use_infinite_query, InfiniteQuery, Page, UseInfiniteCall, UseInfiniteQuery};
pub use mutation::{use_mutation, Mutation, UseMutation};
pub use persist::{QueryPersister, QueryPersisterBuilder};
pub use policy::Refetch;
pub use queries::{use_queries, Queries, QueryGroup};
pub use query::{use_query, Query, UseQuery, UseQueryCall};
pub use retry::{retryable, Backoff, Retry};
pub use status::{MutationState, QueryStatus};
