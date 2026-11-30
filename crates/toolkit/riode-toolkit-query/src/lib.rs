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
//! - [`Retry`] / [`Backoff`]: the retry policy, computed against the injected
//!   clock at spawn time.
//!
//! Why five signals rather than one `Signal<QueryState<T>>`: with one value, a
//! component watching `fetching` would wake on every data write, and a `<for>`
//! over `data` would rebuild because a spinner started. Fine-grained reads are
//! what this framework is for.
//!
//! Deferred, named so it is not quietly assumed: `gc_after` (unobserved entries
//! live until the process ends), `use_infinite_query`, `use_queries`, the
//! persistence adapter, and refetch-on-focus/reconnect/interval policies. Each
//! is specced in `desired-more-toolkit-api.md` §4.

pub mod client;
pub mod entry;
mod flight;
pub mod mutation;
pub mod query;
pub mod retry;
pub mod status;

pub use client::{use_query_client, QueryClient};
pub use entry::Entry;
pub use mutation::{use_mutation, Mutation, UseMutation};
pub use query::{use_query, Query, UseQuery, UseQueryCall};
pub use retry::{retryable, Backoff, Retry};
pub use status::{MutationState, QueryStatus};
