// Responsibility: Facade of riode-toolkit-router — typed navigation, history, guards, layouts.

//! A shell has views, and today it has a `Signal<usize>` if it is lucky. The
//! web's insight (TanStack Router) is that routes are **data with typed
//! parameters and loaders**, not a component tree — which maps onto an enum
//! better than onto React.
//!
//! ```text
//! #[derive(Clone, PartialEq)]
//! enum Route {
//!     Bar,
//!     Launcher { query: String },
//!     Settings { page: SettingsPage },
//! }
//!
//! impl Route for Route { /* to_uri / from_uri: the enum is the wire format */ }
//!
//! let nav = use_router(Route::Bar)
//!     .guard(|from, to| if dirty(from) { Guard::Confirm(..) } else { Guard::Allow })
//!     .loader(|route, client| match route { Route::Launcher { .. } => warm(client), _ => {} })
//!     .call();
//!
//! nav.push(Route::Settings { page: SettingsPage::Network });
//! nav.location().get();      // a projection: rebuilds on navigation only
//! nav.can_go_back().get();
//! ```
//!
//! A parameter cannot be missing (it is a field), a new required parameter is a
//! compile error at every construction site, and there is no `useParams::<T>`
//! string lookup to get wrong.
//!
//! # The four rules this crate enforces
//!
//! - Navigating to the route you are already on is a **no-op**, not a duplicate
//!   entry.
//! - A `replace` overwrites the current entry, so a settings sub-page's first
//!   navigation does not leave a tab the user never saw on the Back path.
//! - A denied navigation leaves `location` **untouched**: guards run before
//!   history moves, so there is no half-applied entry to unwind.
//! - Loaders run **before** the route becomes current, so the destination's first
//!   build finds its data cached or in flight.
//!
//! # Overlays are routes
//!
//! A modal is a stack entry, not a `bool`: `push(Route::Palette { .. })` and
//! Escape/`back()` close it. A modal stack kept in its own `Vec<Modal>` is a
//! second history that disagrees with the first, which is how a shell ends up
//! closing the wrong thing.
//!
//! # Deferred, named so it is not assumed
//!
//! String paths with `useParams` (the enum is the contract), file-based route
//! codegen (no file system router in a compiled binary), and transition
//! ownership (a route says *what*, the animation layer says *how it appears*).

pub mod guard;
pub mod history;
pub mod layout;
pub mod route;
pub mod router;
pub mod use_router;

pub use guard::{decide, Confirm, Decision, Guard, GuardFn};
pub use history::{History, DEFAULT_CAPACITY};
pub use layout::{LayoutBuilder, LayoutRoute};
pub use route::{link_of, path_of, query_param, query_string, LinkError, Route, SCHEME};
pub use router::{Mode, Pending, Router};
pub use use_router::{use_router, RouterBuilder, RouterWithLayout};
