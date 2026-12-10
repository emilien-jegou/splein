// Single responsibility: scoped context values (provide/use) for the component tree.
//
// A context is a value channel from a provider subtree to the consumers inside it — the answer to
// prop drilling, and specifically to values that cannot be threaded as arguments (list rows, which
// builders hand only `(index, item)`; deeply nested chrome).
//
// **A channel is its payload type.** `Ctx<InputController>` names the channel for `InputController`,
// worked out from the type itself, so there is nothing to declare and nothing to keep in step: no
// static, no `initContext!`, no identity that moves when a line is inserted. Two channels over one
// payload type cannot coexist; a payload that needs two channels is a newtype (`struct Title(String)`).
// That is the trade, and it is why the error text names the payload type rather than a position.
//
// Why markers: component children are built EAGERLY — `<Provider><Card/></Provider>` runs `Card()`
// before the provider's element exists — so when a consumer builds, no provider installed by an
// ancestor's *element* is live. Resolution for the common case is therefore tree-structural (ancestor
// walk at evaluation) rather than scope-structural, and values flow through `Signal`s, so every read
// subscribes through the existing observer paths with no new invalidation machinery.
//
// Markers are the right answer for a *value* that must follow a signal: bind one into a prop and the
// node evaluation resolves it, subscribing like any other binding. They are the wrong answer for a
// *service*, which a body must hold while it builds and release when it unmounts — a marker is
// resolved later, and the body has already returned. That case has two doors: a scope opened around
// the subtree ([`context_scope::in_scope`](crate::reactive::context_scope::in_scope), or the DSL's
// `scoped`), or a component that declares `#[context]`, whose body runs once the component is
// mounted beneath its provider. So construction order is not a restriction an author has to reason
// about: read a value with a marker, read a service with a scope or a declaration.
//
// The rule for markers stands: they resolve during node evaluation (props, text, pose), where a node
// is known. Transform them with `.map()`; bind them into props; read resolved signals in handlers.

use std::any::{type_name, Any, TypeId};
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use crate::reactive::context_scope::provided_in_descent;
use crate::reactive::signal::Signal;
use crate::tree::{NodeId, TreeArena};

/// Identity of one context channel: the payload type it carries.
///
/// The payload type *is* the identity, so a channel is nameable without a declaration:
/// [`Ctx::<T>::new`] derives it. Diagnostics name the type through
/// [`type_name`](std::any::type_name), which is why no name is stored here — a `TypeId` is `Copy`,
/// hashable and comparable, and it is the only part that has to travel.
pub type CtxId = TypeId;

/// One context stack frame: the node that opened it and its active providers.
type ContextFrame = (NodeId, Vec<(CtxId, ProviderValue)>);

/// A value established by a provider, type-erased so one `<Provider>` serves every channel.
///
/// Three kinds, and the difference is *when* a consumer sees a change: [`Data::held`] answers the
/// same value every read, [`Data::live`] re-reads a signal at each evaluation, and a channel that was
/// never established is simply absent. A consumer that captures its value once (a `#[context]` body,
/// `use_service`) sees each kind once; a consumer bound into a prop re-resolves, so `live` follows.
#[derive(Clone)]
pub struct Data {
    id: CtxId,
    reader: ProviderValue,
}

impl Data {
    /// A channel over a value: reads answer it as-is. A service — an input controller, a focus
    /// scope — is a `Signal` whose handle never changes, so this is its natural shape.
    pub fn held<T: Clone + 'static>(value: T) -> Self {
        Self {
            id: CtxId::of::<T>(),
            reader: Rc::new(move || {
                let v: T = value.clone();
                let b: Box<dyn Any> = Box::new(v);
                b
            }),
        }
    }

    /// A channel over a signal: every read follows it, and a consumer bound into a prop subscribes
    /// like any other signal read. This is what a theme, a viewport or any value that changes under
    /// a running subtree wants.
    pub fn live<T: Clone + 'static>(signal: Signal<T>) -> Self {
        Self {
            id: CtxId::of::<T>(),
            reader: Rc::new(move || {
                let v: T = signal.get();
                let b: Box<dyn Any> = Box::new(v);
                b
            }),
        }
    }

    pub(crate) fn id(&self) -> CtxId {
        self.id
    }

    pub(crate) fn reader(&self) -> ProviderValue {
        Rc::clone(&self.reader)
    }
}

/// A provided value, type-erased at the node boundary. Built where generics
/// are known (provide site), applied where only dynamics flow.
pub type ProviderValue = Rc<dyn Fn() -> Box<dyn Any>>;

/// One erased map step in a marker chain: `Box<T_in>` to `Box<T_out>`.
/// Construction enforces the types; application is blind but sound.
pub type CtxOp = Rc<dyn Fn(Box<dyn Any>) -> Box<dyn Any>>;

/// Lazy fallback producer (already target-chain-relative, see below).
pub type CtxFallback = Rc<dyn Fn() -> Box<dyn Any>>;

/// A lazily-resolved context read: identity plus a transform chain.
///
/// Markers are data, never values: they compose (`.map()`), convert into
/// props (`IntoProp`), and resolve during node evaluation against the
/// retained ancestor chain. Reading one anywhere else (component bodies,
/// effects, `derived!`) is meaningless — there is no node — so no such API
/// exists, on purpose. Transform markers; bind them; read resolved signals
/// in handlers.
///
/// The marker is also the *name* of a channel (`Ctx::<Theme>::new()`), because the identity is the
/// payload type and needs no declaration. `PhantomData<fn() -> T>` rather than `PhantomData<T>`: a
/// payload that is not `Sync` — a [`PortalRef`](crate::dsl::PortalRef), which is an `Rc` inside —
/// must not make the channel handle unusable.
#[derive(Clone)]
pub struct Ctx<T> {
    id: CtxId,
    ops: Vec<CtxOp>,
    /// Replacement for the whole chain when unprovided. `.map()` replays
    /// over it exactly like a resolved value ("missing behaves as if the
    /// value were the default"), so ordering of `map` vs `get_or` never matters.
    fallback: Option<CtxFallback>,
    _marker: PhantomData<fn() -> T>,
}

impl<T: 'static> Ctx<T> {
    /// The channel that carries `T`.
    pub const fn new() -> Self {
        Self {
            id: CtxId::of::<T>(),
            ops: Vec::new(),
            fallback: None,
            _marker: PhantomData,
        }
    }

    /// Transform resolves with a fallback value when unprovided. The fallback
    /// replaces the whole chain (missing behaves exactly as if the value
    /// were the default) and never panics.
    pub fn get_or(self, default: T) -> Self
    where
        T: Clone,
    {
        Self {
            fallback: Some(Rc::new(move || {
                let v: T = default.clone();
                let b: Box<dyn Any> = Box::new(v);
                b
            })),
            ..self
        }
    }

    /// Transform with a lazily computed fallback, evaluated at most... eagerly at
    /// setup: the closure runs once when `get_or_else` is called (component
    /// build is rare; per-eval laziness would re-run it every frame).
    pub fn get_or_else(self, default: impl Fn() -> T + 'static) -> Self {
        Self {
            fallback: Some(Rc::new(move || {
                let v: T = default();
                let b: Box<dyn Any> = Box::new(v);
                b
            })),
            ..self
        }
    }

    /// This channel's identity: what a scope entry is filed under.
    pub(crate) fn ctx_id(&self) -> CtxId {
        self.id
    }

    /// Transforms the resolved value. Pure value function: runs at each
    /// evaluation under the ambient observer, so signal reads inside `f`
    /// subscribe like any other binding. Composes arbitrarily; the chain is
    /// checked statically (`Ctx<Theme>` → `Ctx<Color>`), applied blindly.
    pub fn map<U: 'static>(self, f: impl Fn(T) -> U + 'static) -> Ctx<U> {
        let mut ops = self.ops;
        ops.push(Rc::new(move |boxed: Box<dyn Any>| {
            let input: T = *boxed
                .downcast::<T>()
                .expect("riode: context op-chain type mismatch (unreachable by construction)");
            let out: U = f(input);
            let b: Box<dyn Any> = Box::new(out);
            b
        }));
        Ctx {
            id: self.id,
            ops,
            fallback: self.fallback,
            _marker: PhantomData,
        }
    }

    /// Resolves to a value now. Reads the ambient evaluation node (set by
    /// reconcile, scheduler rebuilds, and handler dispatch) and walks its
    /// retained ancestors for the nearest provider of this context.
    ///
    /// Panics outside node evaluation and on missing providers without
    /// fallback; both are loud by design (reconcile catches the latter per
    /// flagged node into a placeholder plus a console error).
    pub(crate) fn resolve(&self) -> T
    where
        T: Clone,
    {
        let (_node, providers) = current_frame().expect(
            "riode: context read outside node evaluation — bind markers into props \
             (or transform them with `.map()`); component bodies and effects have no node",
        );
        // Descent first: freshly mounted links don't exist in the retained
        // tree yet (children reconcile before set_children links them), but
        // the lexical provider chain is live on the stack. Innermost wins.
        if let Some(reader) = provided_in_descent(self.id) {
            return apply_ops(reader(), &self.ops);
        }
        if let Some((_, reader)) = providers.into_iter().find(|(id, _)| *id == self.id) {
            return apply_ops(reader(), &self.ops);
        }
        if let Some(fallback) = &self.fallback {
            return apply_ops(fallback(), &self.ops);
        }
        panic!(
            "riode: no provider for context `{}` above the reading node; \
             wrap the subtree in a Provider, or use get_or",
            type_name::<T>()
        );
    }

    /// A resolving closure for retained bindings: same resolution on every
    /// call, so scheduler rebuilds track provider updates.
    pub(crate) fn resolving_closure(&self) -> Rc<dyn Fn() -> T>
    where
        T: Clone,
    {
        let marker = self.clone();
        Rc::new(move || marker.resolve())
    }
}

impl<T: 'static> Default for Ctx<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// Applies an op chain to a produced value, downcasting to the marker type.
/// Construction enforces the chain, so a mismatch here is an engine bug.
fn apply_ops<T: 'static>(mut boxed: Box<dyn Any>, ops: &[CtxOp]) -> T {
    for op in ops {
        boxed = op(boxed);
    }
    *boxed
        .downcast::<T>()
        .expect("riode: context op-chain output mismatch (unreachable by construction)")
}

// The node currently under evaluation, plus a snapshot of its nearest providers.
thread_local! {
    /// Set by RAII guards at reconcile (per node), scheduler rebuilds, and
    /// handler dispatch; always restored, never leaked across regions.
    static CURRENT: RefCell<Option<ContextFrame>> =
        const { RefCell::new(None) };
}
/// Installs an evaluation node; restores the previous one on drop (regions nest:
/// scheduler rebuilds reconcile children, handlers fire inside dispatch).
pub(crate) struct CurrentGuard {
    prev: Option<(NodeId, Vec<(CtxId, ProviderValue)>)>,
}

/// Enters node evaluation context with a cloned ancestor-provider snapshot.
pub(crate) fn enter_node(id: NodeId, arena: &TreeArena) -> CurrentGuard {
    let providers = provider_chain(arena, id);
    let prev = CURRENT.with(|current| current.replace(Some((id, providers))));
    CurrentGuard { prev }
}

impl Drop for CurrentGuard {
    fn drop(&mut self) {
        CURRENT.with(|current| {
            current.replace(self.prev.take());
        });
    }
}

pub(crate) fn current_frame() -> Option<(NodeId, Vec<(CtxId, ProviderValue)>)> {
    CURRENT.with(|current| current.borrow().clone())
}

fn provider_chain(arena: &TreeArena, node: NodeId) -> Vec<(CtxId, ProviderValue)> {
    let mut providers = Vec::new();
    let mut cursor = Some(node);
    while let Some(id) = cursor {
        if !arena.is_valid(id) {
            break;
        }
        if let Some(entries) = arena.get(id).state.core.provided.as_ref() {
            providers.extend(
                entries
                    .iter()
                    .map(|(context, reader)| (*context, Rc::clone(reader))),
            );
        }
        cursor = arena.parent(id);
    }
    providers
}

#[cfg(test)]
#[path = "context_tests.rs"]
mod tests;
