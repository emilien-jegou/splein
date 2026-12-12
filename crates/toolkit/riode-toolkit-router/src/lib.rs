// Responsibility: Facade of riode-toolkit-router — typed navigation, history, guards, layouts.

//! A shell has views, and today it has a `Signal<usize>` if it is lucky. The
//! web's insight (TanStack Router) is that routes are **data with typed
//! parameters and loaders**, not a component tree — which maps onto an enum
//! better than onto React.
//!
//! ```rust
//! # use std::cell::RefCell;
//! # use std::rc::Rc;
//! # use riode_core::reactive::hooks::Cx;
//! # use riode_core::reactive::{ambient_guard, ReactiveRuntime};
//! use riode_toolkit_router::{link_of, path_of, use_router, Guard, LinkError, Route};
//! # #[derive(Clone, Debug, PartialEq, Eq)]
//! # enum Screen { Bar, Settings { page: &'static str } }
//! # impl Route for Screen {
//! #     fn to_uri(&self) -> String {
//! #         match self {
//! #             Self::Bar => link_of(&["bar"]),
//! #             Self::Settings { page } => link_of(&["settings", page]),
//! #         }
//! #     }
//! #     fn from_uri(uri: &str) -> Result<Self, LinkError> {
//! #         let (path, _query) = path_of(uri)?;
//! #         match path {
//! #             "bar" => Ok(Self::Bar),
//! #             _settings => Ok(Self::Settings { page: "network" }),
//! #         }
//! #     }
//! # }
//! # let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
//! # let _ambient = ambient_guard(&runtime);
//! # let cx = Cx::new(Rc::clone(&runtime));
//! # cx.enter_keyed("shell", || {
//! let nav = use_router(Screen::Bar)
//!     .guard(|_from, to| match to {
//!         Screen::Settings { .. } => Guard::Deny,
//!         Screen::Bar => Guard::Allow,
//!     })
//!     .call();
//!
//! // Denied: the decision is made before the stack moves, so nothing moves.
//! nav.push(Screen::Settings { page: "network" });
//! nav.location_value();       // Screen::Bar
//! nav.can_go_back().get();    // false
//! # });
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

/// The `guard` module.
pub mod guard;
/// The `history` module.
pub mod history;
/// The `layout` module.
pub mod layout;
/// The `route` module.
pub mod route;
/// The `router` module.
pub mod router;
/// The `use_router` module.
pub mod use_router;

pub use guard::{decide, Confirm, Decision, Guard, GuardFn};
pub use history::{History, DEFAULT_CAPACITY};
pub use layout::{LayoutBuilder, LayoutRoute};
pub use route::{link_of, path_of, query_param, query_string, LinkError, Route, SCHEME};
pub use router::{Mode, Pending, Router, LOCATION_KEY};
pub use use_router::{use_router, RouterBuilder, RouterWithLayout};
