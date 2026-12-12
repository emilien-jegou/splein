// Responsibility: Facade of riode-toolkit-store — scoped, typed, reactive persistence.

//! `JsonConfig` in `riode-toolkit-io` is a typed *whole-file* config: one struct,
//! one path. It is right for `bar.json` and wrong for a per-key value, a session
//! scope, or an evictable cache. Those are this crate.
//!
//! Three lifetimes, one API ([`Scope`]):
//!
//! | Scope | Where | Reload | Restart |
//! | :--- | :--- | :--- | :--- |
//! | `Persistent` | `$XDG_DATA_HOME/<shell>` | survives | survives |
//! | `Session` | `$XDG_RUNTIME_DIR/<shell>` | survives | dies |
//! | `Cache` | `$XDG_CACHE_HOME/<shell>` | survives | survives, losable |
//!
//! - [`use_stored`] / [`use_scoped`]: a typed value as a signal, written behind.
//! - [`use_cached`]: an entry with a lifetime, absent after its TTL.
//! - [`use_record`]: a versioned record with a migration chain, and the rule
//!   that a payload from a newer binary is refused rather than downgraded.
//! - [`use_storage`]: the handle — `flush`, `keys`, `remove`, and
//!   [`Storage::namespace`], the key space a library should take so two crates
//!   that pick the same key stop sharing a file.
//!
//! Session scope is the one the web cannot express and this project needs: a
//! hot reload is cheap and common here, so "state died because I edited my
//! shell" is a bug class with no `sessionStorage` equivalent.
//!
//! Deferred, named so it is not assumed: external-edit watching (`notify` +
//! `MtimeWatch`), the cross-process writer lock (`fs4`), the fjall backend for
//! large values, and LRU eviction under a byte budget for the cache scope.

//! The one-line join is [`use_persist`]: it takes any existing signal and
//! gives it a durable home in a scope, without the store becoming the source
//! of truth.
//!
//! ```rust,no_run
//! use riode_core::prelude::*;
//! use riode_toolkit_store::{use_persist, use_stored, Scope};
//!
//! // a value that lives in a scope from birth:
//! let volume = use_stored("audio.volume", 0.8);
//!
//! // or attach durability to a signal you already own:
//! let filter = use_signal(String::new());
//! let filter = use_persist(filter, Scope::Session, "launcher.filter");
//! ```
/// The `backend` module.
pub mod backend;
/// The `clock` module.
pub mod clock;
mod entries;
mod lock;
/// The `namespace` module.
pub mod namespace;

mod naming;
/// The `paths` module.
pub mod paths;
/// The `persist` module.
pub mod persist;
/// The `record` module.
pub mod record;
/// The `scope` module.
pub mod scope;
/// The `storage` module.
pub mod storage;
/// The `value` module.
pub mod value;
/// The `watch` module.
pub mod watch;
/// The `write` module.
pub mod write;

mod handle;

pub use backend::Backend;
pub use clock::{Clock, ManualClock, SystemClock};
pub use namespace::Namespace;
pub use paths::ensure_dir;
pub use persist::{persist_with, use_persist};
pub use record::{use_record, Migration, Record, UseRecord};
pub use scope::{Paths, Scope};
pub use storage::{use_storage, DrainReport, Storage};
pub use value::{use_cached, use_scoped, use_stored, Cached};
pub use watch::{use_watched, Watched, POLL};
pub use write::WriteBehind;
