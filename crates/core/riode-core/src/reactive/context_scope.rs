// Responsibility: Construction-time context scopes — a provider that is live while a subtree builds.
//
// The default is eager: children are built before the element that will provide for them exists, so
// a component body cannot read an ancestor value and a marker is bound into a prop instead (see
// `reactive::context`). This module holds the other order — a scope the *caller* opens around a
// subtree, live on the stack for exactly as long as the subtree is being constructed:
//
// ```ignore
// scoped(&[Theme.provide(theme)], || view! { <Card/> })
// ```
//
// Inside it, [`Context::get_now`] resolves immediately and [`use_service`] retains the value for the
// component's lifetime. This is what a *service* needs — an input controller, a focus scope, a
// handle a body must hold and later release — where a marker cannot help: a marker is resolved by a
// later node evaluation, and the body has already returned by then.

use std::any::{Any, type_name};
use std::cell::RefCell;
use std::rc::Rc;

use super::context::{current_frame, Ctx, CtxId, Data, ProviderValue};

// The lexical scope chain for the construction in progress: entries pushed as a scope opens over a
// subtree that is being built, popped when it closes. One stack, innermost wins, so a nested scope
// shadows the one above it exactly as a nested `Provider` would at reconcile.
thread_local! {
    static SCOPE: RefCell<Vec<(CtxId, ProviderValue)>> = const { RefCell::new(Vec::new()) };
}

/// Builds `body` with `grants` live, so anything constructed inside can read them while it builds.
///
/// Panic-safe by construction: the guard restores the stack length on drop, so a body that unwinds
/// cannot strand a grant for the next subtree. A stranded grant would be a value outliving its
/// provider, which is the one failure a scope exists to prevent.
pub fn in_scope<T>(grants: &[Data], body: impl FnOnce() -> T) -> T {
    let entries: Vec<(CtxId, ProviderValue)> = grants
        .iter()
        .map(|grant| (grant.id(), grant.reader()))
        .collect();
    let _guard = enter_descent(&entries);
    body()
}

/// Pushes entries for one construction region; pops exactly that many on drop.
pub(crate) struct DescentGuard {
    depth: usize,
}

/// Opens a construction region for `entries`. Empty grants push nothing and cost one branch, which
/// is the common case: most subtrees have no scope of their own.
pub(crate) fn enter_descent(entries: &[(CtxId, ProviderValue)]) -> DescentGuard {
    let depth = SCOPE.with(|scope| {
        let mut stack = scope.borrow_mut();
        let depth = stack.len();
        stack.extend(entries.iter().map(|(id, reader)| (*id, Rc::clone(reader))));
        depth
    });
    DescentGuard { depth }
}

impl Drop for DescentGuard {
    fn drop(&mut self) {
        SCOPE.with(|scope| scope.borrow_mut().truncate(self.depth));
    }
}

/// Innermost entry for a context in the construction region, if one is open for it.
pub(crate) fn provided_in_descent(id: CtxId) -> Option<ProviderValue> {
    SCOPE.with(|scope| {
        scope
            .borrow()
            .iter()
            .rev()
            .find(|(key, _)| *key == id)
            .map(|(_, value)| Rc::clone(value))
    })
}

impl<T: 'static> Ctx<T> {
    /// Reads this channel **now**, while the tree is still being built: the nearest enclosing
    /// construction scope, else the providers of the node being evaluated (a rebuild runs outside
    /// the scope that mounted it, but its retained ancestors are still there).
    ///
    /// `None` when nothing provides it. This is the door a declaration uses, because absence is a
    /// rendering answer rather than an incident: the caller decides whether that is an empty element
    /// and one log line (a required `#[context]`) or simply `None` (an `Option` payload).
    pub fn now(&self) -> Option<T>
    where
        T: Clone,
    {
        if let Some(reader) = provided_in_descent(self.ctx_id()) {
            return Some(reread(reader()));
        }
        let (_, providers) = current_frame()?;
        let (_, reader) = providers.into_iter().find(|(id, _)| *id == self.ctx_id())?;
        Some(reread(reader()))
    }

    /// The value, or a panic naming the payload type — the construction-time twin of a marker's
    /// resolution: a marker is resolved by a later node evaluation, this answers now.
    ///
    /// Honest for a hand-written scope, which is a claim that the value is there. A component whose
    /// absence should be survivable declares `#[context]` (required: an empty element and one console
    /// line) or takes the payload as an `Option`.
    pub fn get_now(&self) -> T
    where
        T: Clone,
    {
        self.now().unwrap_or_else(|| {
            panic!(
                "riode: nothing provides `{}` where this subtree is built — open a scope with \
                 `scoped`/`in_scope`, or declare the value with `#[context]`",
                type_name::<T>()
            )
        })
    }

    /// [`Ctx::get_now`] with a fallback for an unprovided channel: no panic, the default is the
    /// answer. A provided value always wins, so a default can never mask a real one.
    pub fn get_now_or(&self, default: T) -> T
    where
        T: Clone,
    {
        self.now().unwrap_or(default)
    }
}

/// Downcasts a produced value to the channel's type. The generic is known where `provide` was
/// called, so a mismatch here is a framework bug rather than a caller's.
fn reread<T: 'static>(boxed: Box<dyn Any>) -> T {
    *boxed
        .downcast::<T>()
        .expect("riode: context value type mismatch (unreachable by construction)")
}
