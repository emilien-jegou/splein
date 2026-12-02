// Responsibility: The Router handle — one navigation stack per runtime, guarded and preloaded.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::computed::Computed;
use riode_core::reactive::signal::Signal;
use riode_toolkit_common::cancel::Canceller;
use riode_toolkit_common::Shared;
use riode_toolkit_query::QueryClient;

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
        let location = Computed::new(runtime.clone(), move || stack.get().current().clone());
        let cursor = stack;
        let back = Computed::new(runtime.clone(), move || cursor.get().can_go_back());
        let ahead_seed = stack;
        let ahead = Computed::new(runtime.clone(), move || ahead_seed.get().can_go_forward());
        let depth_seed = stack;
        let depth = Computed::new(runtime.clone(), move || depth_seed.get().depth());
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
            self.commit(pending.target, pending.mode);
        }
    }

    /// Drops a pending confirmation without navigating.
    pub fn cancel(&self) {
        self.state.pending.set(None);
    }

    /// Rebases the stack onto a restored location (§6.8).
    pub fn restore(&self, route: R) {
        self.retire();
        self.state.stack.update(|stack| stack.reset(route));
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

    fn commit(&self, route: R, mode: Mode) {
        // The previous navigation's in-flight warms are stale the moment the
        // stack moves again: retire them before arming new ones. Every loader's
        // canceller is kept — keeping only the last would drop the earlier
        // loaders' work uncancelled and unretirable.
        self.retire();
        // Loaders run *before* the route becomes current, so the destination's
        // first build finds its data cached or in flight. A loader that fails
        // only warms less of the cache; it never blocks the navigation.
        // Snapshot, not a live borrow: a loader that re-enters the router
        // borrows the same cell, and a borrow held across user code would
        // panic.
        let loaders = self.state.loaders.borrow().clone();
        let mut warm = Vec::new();
        for loader in loaders.iter() {
            warm.push(loader(&route, &self.client));
        }
        *self.state.in_flight.borrow_mut() = warm;
        // In place, not read-modify-write: `get()` clones the whole `History`
        // (up to 64 routes, strings included) on every navigation, and `set()`
        // re-notifies even when nothing moved.
        let mut moved = false;
        self.state.stack.update(|stack| {
            moved = match mode {
                Mode::Push => stack.push(route),
                Mode::Replace => stack.replace(route),
            };
        });
        if moved {
            // Any navigation that lands retires a prompt: leaving it armed
            // would render a question about a target the shell already left,
            // and answering it would navigate somewhere nobody asked for.
            self.state.pending.set(None);
        } else {
            // A no-op commit (re-navigating to the current route) leaves the
            // stack untouched, so it must leave no question armed either — a
            // later `resolve(true)` would otherwise commit a stale target.
            self.state.pending.set(None);
        }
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

