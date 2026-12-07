// Responsibility: The layout projection — a shell matches on a layout, a body on a route.

// The web's nested routes are a tree, and a tree that changes shape remounts
// everything under it: navigating from `/settings/network` to `/settings/display`
// rebuilds the settings chrome along with the panel. A projection over the
// location is the same information without the remount: the shell reads a
// layout, the body reads a route, and only a layout *change* remounts anything.

use std::rc::Rc;

use riode_core::reactive::computed::Computed;
use riode_toolkit_common::{use_runtime, Canceller};

use crate::route::Route;
use crate::router::Router;
use crate::use_router::{state_of, RouterBuilder};

/// A router plus its layout projection.
pub struct LayoutRoute<R: Route, L: Clone + PartialEq + 'static> {
    router: Router<R>,
    layout: Computed<L>,
}

impl<R: Route, L: Clone + PartialEq + 'static> LayoutRoute<R, L> {
    pub(crate) fn new(
        router: Router<R>,
        project: Rc<dyn Fn(&R) -> L>,
        runtime: &riode_toolkit_common::Runtime,
    ) -> Self {
        let location = router.location();
        let layout = Computed::new(runtime.clone(), move || project(&location.get()));
        Self { router, layout }
    }

    /// The router, for navigation.
    pub fn router(&self) -> Router<R> {
        self.router.clone()
    }

    /// The layout the current route belongs to.
    pub fn layout(&self) -> Computed<L> {
        self.layout.clone()
    }
}

/// The builder `.layout(..)` produces.
pub struct LayoutBuilder<R: Route, L: Clone + PartialEq + 'static> {
    pub(crate) inner: RouterBuilder<R>,
    pub(crate) project: Rc<dyn Fn(&R) -> L>,
}

impl<R: Route, L: Clone + PartialEq + 'static> LayoutBuilder<R, L> {
    pub(crate) fn new(inner: RouterBuilder<R>, project: Rc<dyn Fn(&R) -> L>) -> Self {
        Self { inner, project }
    }

    /// Adds a guard, as [`RouterBuilder::guard`] does.
    pub fn guard(mut self, guard: impl Fn(&R, &R) -> crate::guard::Guard<R> + 'static) -> Self {
        self.inner = self.inner.guard(guard);
        self
    }

    /// Adds a loader, as [`RouterBuilder::loader`] does.
    pub fn loader(
        mut self,
        loader: impl Fn(&R, &riode_toolkit_query::QueryClient) -> Canceller + 'static,
    ) -> Self {
        self.inner = self.inner.loader(loader);
        self
    }

    /// Builds the layout-aware handle for the current component body.
    pub fn call(self) -> crate::use_router::RouterWithLayout<R, L> {
        self.install(&use_runtime())
    }

    /// Builds the layout-aware handle for `runtime` — the door [`call`](Self::call) is the ambient
    /// shorthand for.
    pub fn install(
        self,
        runtime: &riode_toolkit_common::Runtime,
    ) -> crate::use_router::RouterWithLayout<R, L> {
        let state = state_of(runtime, self.inner);
        let router = Router::new(state, riode_toolkit_query::query_client_of(runtime));
        let route = LayoutRoute::new(router, self.project, runtime);
        crate::use_router::RouterWithLayout { route }
    }
}
