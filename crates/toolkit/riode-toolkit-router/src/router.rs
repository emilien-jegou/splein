// Responsibility: The Router handle — one navigation stack per runtime, guarded and preloaded.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::computed::Computed;
use riode_core::reactive::hooks::{use_effect, use_signal, Teardown};
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::cancel::Canceller;
use riode_toolkit_common::Shared;
use riode_toolkit_query::QueryClient;
use riode_toolkit_store::{persist_with, Scope, Storage};

/// The store key the location lives under, in whatever scope [`Router::reopen_from`] was given.
pub const LOCATION_KEY: &str = "router.location";

use crate::guard::{decide, Confirm, Decision, GuardFn};
use crate::history::History;
use crate::route::{LinkError, Route};

/// Whether a navigation adds an entry or overwrites the current one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Grows the stack.
    Push,
    /// Overwrites the current entry.
    Replace,
}

/// A navigation waiting on the user.
#[derive(Clone, Debug)]
pub struct Pending<R: Route> {
    /// Where the navigation wants to go.
    pub target: R,
    /// How it wants to get there.
    pub mode: Mode,
    /// The question to ask.
    pub confirm: Confirm,
}

pub(crate) type LoaderFn<R> = Rc<dyn Fn(&R, &QueryClient) -> Canceller>;

/// Everything the router owns, per runtime.
///
/// One stack per route type per runtime: two components that call `use_router`
/// with the same enum are looking at the same location, which is the only
/// behaviour that makes a layout projection (§6.3) possible at all.
pub(crate) struct RouterState<R: Route> {
    stack: Signal<History<R>>,
    location: Computed<R>,
    back: Computed<bool>,
    ahead: Computed<bool>,
    depth: Computed<usize>,
    pending: Signal<Option<Pending<R>>>,
    guards: RefCell<Vec<GuardFn<R>>>,
    loaders: RefCell<Vec<LoaderFn<R>>>,
    /// The in-flight warm from the previous navigation: one per loader, retired
    /// when the stack moves again.
    in_flight: RefCell<Vec<Canceller>>,
}

impl<R: Route> RouterState<R> {
    pub(crate) fn new(root: R, capacity: usize, runtime: &riode_toolkit_common::Runtime) -> Self {
        let stack = Signal::new(runtime.clone(), History::with_capacity(root, capacity));
        let location = Computed::new(runtime.clone(), move || stack().current().clone());
        let cursor = stack;
        let back = Computed::new(runtime.clone(), move || cursor().can_go_back());
        let ahead_seed = stack;
        let ahead = Computed::new(runtime.clone(), move || ahead_seed().can_go_forward());
        let depth_seed = stack;
        let depth = Computed::new(runtime.clone(), move || depth_seed().depth());
        let pending = Signal::new(runtime.clone(), None);
        Self {
            stack,
            location,
            back,
            ahead,
            depth,
            pending,
            guards: RefCell::new(Vec::new()),
            loaders: RefCell::new(Vec::new()),
            in_flight: RefCell::new(Vec::new()),
        }
    }

    pub(crate) fn guards_mut(&self) -> std::cell::RefMut<'_, Vec<GuardFn<R>>> {
        self.guards.borrow_mut()
    }

    pub(crate) fn loaders_mut(&self) -> std::cell::RefMut<'_, Vec<LoaderFn<R>>> {
        self.loaders.borrow_mut()
    }
}

/// A navigation that lands: the route the stack is about to be on.
///
/// Only a landing has warms to start, so `warm` and `land` live here — a
/// navigation to the route already current has no value of this type to call them
/// on, which is what stopped a no-op navigation from starting every loader and
/// cancelling the previous navigation's warms.
pub(crate) struct Committed<R: Route> {
    /// The route this landing is for.
    route: R,
}

impl<R: Route> Committed<R> {
    /// The landing `route` would be, or `None` when the stack is already there.
    ///
    /// The question is [`History::moves`] — the same rule `push` and `replace`
    /// apply — asked before the write, so the warms can run first.
    fn of(stack: &History<R>, route: R) -> Option<Self> {
        stack.moves(&route).then_some(Self { route })
    }

    /// A landing that is not a comparison: a restore always rebases.
    fn new(route: R) -> Self {
        Self { route }
    }

    /// Retires the previous navigation's warms and starts this one's.
    ///
    /// Every loader's canceller is kept — keeping only the last would drop the
    /// earlier loaders' work uncancelled and unretirable. A loader that fails only
    /// warms less of the cache; it never blocks the navigation.
    fn warm(&self, router: &Router<R>) {
        router.retire();
        // Snapshot, not a live borrow: a loader that re-enters the router borrows
        // the same cell, and a borrow held across user code would panic.
        let loaders = router.state.loaders.borrow().clone();
        let mut warm = Vec::new();
        for loader in loaders.iter() {
            warm.push(loader(&self.route, &router.client));
        }
        *router.state.in_flight.borrow_mut() = warm;
    }

    /// Warms the destination, then makes it current.
    ///
    /// The order is this type's rather than a line of the caller's: the warms run
    /// before the write, because the write dispatches the destination's build
    /// synchronously and its first build must find the data cached or in flight.
    fn land(self, router: &Router<R>, mode: Mode) {
        self.warm(router);
        let route = self.route;
        router.state.stack.update(|stack| {
            match mode {
                Mode::Push => stack.push(route.clone()),
                Mode::Replace => stack.replace(route.clone()),
            };
        });
    }
}

/// The navigation handle a view calls.
#[derive(Clone)]
pub struct Router<R: Route> {
    pub(crate) state: Shared<RouterState<R>>,
    pub(crate) client: Shared<QueryClient>,
}

impl<R: Route> Router<R> {
    pub(crate) fn new(state: Shared<RouterState<R>>, client: Shared<QueryClient>) -> Self {
        Self { state, client }
    }

    /// The runtime's cache, for a loader that prefetches.
    pub fn client(&self) -> &QueryClient {
        &self.client
    }

    /// The current route, as a projection: a view that reads it rebuilds on
    /// navigation and on nothing else.
    pub fn location(&self) -> Computed<R> {
        self.state.location.clone()
    }

    /// The current route right now.
    pub fn location_value(&self) -> R {
        self.state.location.get()
    }

    /// Whether `back` would move.
    pub fn can_go_back(&self) -> Computed<bool> {
        self.state.back.clone()
    }

    /// Whether `forward` would move.
    pub fn can_go_forward(&self) -> Computed<bool> {
        self.state.ahead.clone()
    }

    /// How many entries the stack holds.
    pub fn depth(&self) -> Computed<usize> {
        self.state.depth.clone()
    }

    /// The navigation waiting on a confirmation, if any. A host renders the
    /// prompt from here and answers with [`Router::resolve`].
    pub fn pending(&self) -> Signal<Option<Pending<R>>> {
        self.state.pending
    }

    /// Navigates, growing the stack.
    ///
    /// Navigating to the current route is a no-op; a guard that denies leaves
    /// the stack untouched.
    pub fn push(&self, route: R) {
        self.navigate(route, Mode::Push);
    }

    /// Navigates, overwriting the current entry.
    pub fn replace(&self, route: R) {
        self.navigate(route, Mode::Replace);
    }

    /// Follows a link (`riode://settings/network`), reporting a bad one.
    ///
    /// One parser, two front doors: this is what `riode ipc navigate` calls.
    pub fn push_uri(&self, uri: &str) -> Result<(), LinkError> {
        let route = R::from_uri(uri)?;
        self.push(route);
        Ok(())
    }

    /// Steps back. Not guarded: `back` is the user's own history.
    pub fn back(&self) {
        self.step(History::back);
    }

    /// Steps forward.
    pub fn forward(&self) {
        self.step(History::forward);
    }

    /// Answers a pending confirmation.
    pub fn resolve(&self, accepted: bool) {
        let Some(pending) = self.state.pending.get() else {
            return;
        };
        self.state.pending.set(None);
        if accepted {
            if let Some(landed) = self.landing(pending.target) {
                landed.land(self, pending.mode);
            }
        }
    }

    /// Drops a pending confirmation without navigating.
    pub fn cancel(&self) {
        self.state.pending.set(None);
    }

    /// Reopens where the app was: restores the location kept in `scope`, and keeps it up to date.
    ///
    /// The store's session scope is the usual answer — "survives a reload, dies with the process" is exactly
    /// what a location is, and a shell that reopened yesterday's settings page would be a bug. Call it once,
    /// after the router is built.
    ///
    /// What is persisted is the **URI**, not the route value: it is the same string `push_uri` parses and the
    /// same one an IPC link carries, so a route whose enum gained a field does not fail to deserialize — a
    /// URI it no longer understands is simply not restored.
    ///
    /// Restoring bypasses guards on purpose: [`restore`](Self::restore) is a landing, and a guard that asks
    /// "are you sure" before the app has drawn a frame cannot be answered.
    pub fn reopen_from(&self, scope: Scope) {
        self.reopen_with(riode_toolkit_store::storage::use_storage(scope));
    }

    /// [`reopen_from`](Self::reopen_from) against an explicit store — for a test, or an app that keeps its
    /// data somewhere the platform does not dictate.
    pub fn reopen_with(&self, storage: Rc<Storage>) {
        // First-attempt facts, not per-rebuild ones: a rebuild that restored again would undo whatever the
        // user has navigated to since.
        let once = riode_toolkit_common::use_cell(|| false);
        let saved = persist_with(use_signal(String::new()), storage, LOCATION_KEY);
        if !*once.borrow() {
            *once.borrow_mut() = true;
            let stored = saved();
            if !stored.is_empty() {
                match R::from_uri(&stored) {
                    Ok(route) => self.restore(route),
                    // A route this build no longer understands: start where the app says, rather than
                    // showing an error nobody asked to see at launch.
                    Err(error) => tracing::debug!(
                        target: "riode::toolkit",
                        uri = stored.as_str(),
                        %error,
                        "router: the persisted location does not parse; starting at the root"
                    ),
                }
            }
        }
        // Write on every navigation, from the location itself rather than from each `push`: a restore, a
        // `back` and a link all move the same computed value, so there is one place to keep in step.
        let location = self.location();
        use_effect(move || {
            saved.set(location().to_uri());
            Box::new(|| {}) as Teardown
        });
    }

    /// Rebases the stack onto a restored location (§6.8).
    ///
    /// A restore is a landing like any other: the warms are started for the route
    /// that is about to become current, and the previous navigation's are retired
    /// by the same call.
    pub fn restore(&self, route: R) {
        let landed = Committed::new(route);
        landed.warm(self);
        self.state
            .stack
            .update(|stack| stack.reset(landed.route.clone()));
        self.state.pending.set(None);
    }

    fn navigate(&self, route: R, mode: Mode) {
        let from = self.location_value();
        // Snapshot, not a live borrow: a guard that re-enters the router (a
        // callback that builds the runtime's router) borrows the same cell, and
        // a borrow held across user code would panic.
        let guards = self.state.guards.borrow().clone();
        let decision = decide(&guards, &from, &route);
        match decision {
            Decision::Deny => tracing::debug!(
                target: "riode::toolkit",
                to = route.to_uri().as_str(),
                "router: navigation denied by a guard"
            ),
            Decision::Proceed(target) => self.commit(target, mode),
            Decision::Ask { target, confirm } => {
                self.state.pending.set(Some(Pending {
                    target,
                    mode,
                    confirm,
                }));
            }
        }
    }

    /// The landing a navigation to `route` would be, or `None` when it would not
    /// move.
    ///
    /// Asking is what lets the router warm before the stack moves. The question is
    /// the history's own rule ([`History::moves`]), so the answer and the write
    /// cannot disagree; the `History` clone it costs is one navigation's worth of
    /// small routes, against a first paint that has no data.
    fn landing(&self, route: R) -> Option<Committed<R>> {
        Committed::of(&self.state.stack.get(), route)
    }

    fn commit(&self, route: R, mode: Mode) {
        // A prompt never survives a commit: leaving it armed would render a
        // question about a target the shell has already decided, and answering it
        // would navigate somewhere nobody asked for.
        self.state.pending.set(None);
        if let Some(landed) = self.landing(route) {
            landed.land(self, mode);
        }
        // Otherwise this is re-navigating to where you are: not a navigation. No
        // loader runs for it, and the previous navigation's warms stand — they are
        // warming the route the shell is still on.
    }

    fn step(&self, step: impl FnOnce(&mut History<R>) -> bool) {
        let mut moved = false;
        self.state.stack.update(|stack| moved = step(stack));
        // A no-op step (a `back()` at the bottom of the stack, a `forward()`
        // with nothing ahead) leaves the stack exactly where it was — so it
        // must also leave no confirmation armed: a later `resolve(true)` would
        // otherwise commit a stale target nobody navigated to. A moved step is
        // a navigation: it retires the previous in-flight warm like a landing.
        if moved {
            self.retire();
        }
        self.state.pending.set(None);
    }

    /// Cancels every in-flight warm the loaders left behind.
    fn retire(&self) {
        let in_flight: Vec<_> = self.state.in_flight.borrow_mut().drain(..).collect();
        for cancel in in_flight {
            cancel.cancel();
        }
    }
}
