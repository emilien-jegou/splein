// Responsibility: use_router — the builder that registers guards and loaders, and call it.

// Registration happens once, inside the per-runtime initialiser, not on every
// rebuild of the calling body: a guard registered per build would be evaluated
// once per frame. The consequence is stated rather than hidden: the *first*
// `use_router` call for a route type defines the guards and loaders, and a second
// call site joins the same router without adding any.

use std::rc::Rc;

use riode_toolkit_common::{use_runtime, Canceller, Shared};
use riode_toolkit_query::{query_client_of, QueryClient};

use crate::guard::{Guard, GuardFn};
use crate::history::DEFAULT_CAPACITY;
use crate::layout::{LayoutBuilder, LayoutRoute};
use crate::route::Route;
use crate::router::{LoaderFn, Router, RouterState};

/// Starts the router: `use_router(Route::Bar).guard(..).call()`.
pub fn use_router<R: Route>(initial: R) -> RouterBuilder<R> {
    RouterBuilder {
        initial,
        capacity: DEFAULT_CAPACITY,
        guards: Vec::new(),
        loaders: Vec::new(),
    }
}

/// Collects what the app declares about its navigation.
pub struct RouterBuilder<R: Route> {
    pub(crate) initial: R,
    pub(crate) capacity: usize,
    pub(crate) guards: Vec<GuardFn<R>>,
    pub(crate) loaders: Vec<LoaderFn<R>>,
}

impl<R: Route> RouterBuilder<R> {
    /// How many entries the stack keeps before dropping the oldest.
    pub fn capacity(mut self, capacity: usize) -> Self {
        self.capacity = capacity;
        self
    }

    /// Adds a guard, evaluated in registration order; the last non-`Allow` wins.
    pub fn guard(mut self, guard: impl Fn(&R, &R) -> Guard<R> + 'static) -> Self {
        self.guards.push(Rc::new(guard));
        self
    }

    /// Adds a loader, run on every `push`/`replace` *before* the route becomes
    /// current.
    ///
    /// The loaders' job is to warm the cache the destination will read — the
    /// difference between a view that pops in with content and one that pops in
    /// with a spinner. A loader that fails does not block navigation.
    pub fn loader(mut self, loader: impl Fn(&R, &QueryClient) -> Canceller + 'static) -> Self {
        self.loaders.push(Rc::new(loader));
        self
    }

    /// Projects the location onto a layout, so a route change *within* one layout
    /// does not remount it.
    pub fn layout<L>(self, project: impl Fn(&R) -> L + 'static) -> LayoutBuilder<R, L>
    where
        L: Clone + PartialEq + 'static,
    {
        LayoutBuilder::new(self, Rc::new(project))
    }

    /// Builds the handle for the current component body.
    pub fn call(self) -> Router<R> {
        self.install(&use_runtime())
    }

    /// Builds the handle for `runtime`.
    ///
    /// The door [`call`](Self::call) is the ambient shorthand for: the router's state and the query
    /// cache it resolves through are both per-runtime, so a test that holds a runtime builds one
    /// without standing in a body.
    pub fn install(self, runtime: &riode_toolkit_common::Runtime) -> Router<R> {
        let state = state_of(runtime, self);
        Router::new(state, query_client_of(runtime))
    }
}

/// The runtime's router state, created on first use.
pub(crate) fn state_of<R: Route>(
    runtime: &riode_toolkit_common::Runtime,
    builder: RouterBuilder<R>,
) -> Shared<RouterState<R>> {
    let seed = runtime.clone();
    let initial = builder.initial;
    let capacity = builder.capacity;
    let guards = builder.guards;
    let loaders = builder.loaders;
    Shared::with(runtime, move || {
        let state = RouterState::new(initial, capacity, &seed);
        state.guards_mut().extend(guards);
        state.loaders_mut().extend(loaders);
        state
    })
}

/// The router, plus the layout it projects onto — what `.layout(..).call()`
/// returns.
pub struct RouterWithLayout<R: Route, L: Clone + PartialEq + 'static> {
    pub(crate) route: LayoutRoute<R, L>,
}

impl<R: Route, L: Clone + PartialEq + 'static> RouterWithLayout<R, L> {
    /// The router itself, for navigation.
    pub fn router(&self) -> Router<R> {
        self.route.router()
    }

    /// The layout the current route belongs to. A view matches on it; a change
    /// remounts the shell, a route change *within* the same layout does not.
    pub fn layout(&self) -> riode_core::reactive::computed::Computed<L> {
        self.route.layout()
    }

    /// The current route, for the body inside the layout — the `child()` of a
    /// shell that has no per-route copy-paste.
    pub fn child(&self) -> riode_core::reactive::computed::Computed<R> {
        self.route.router().location()
    }
}
