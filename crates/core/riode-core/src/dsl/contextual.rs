// Responsibility: A component whose body runs at reconcile, so the `#[context]` values it declares
// can be read from the providers above the node it will occupy.

// A tag is a builder chain: `.build()` runs the body while the children are still being constructed,
// so a body that names a context runs before any provider above it exists. A component that declares
// `#[context]` is therefore built as this element instead — a thunk and a settle-once slot, handed to
// the reconciler — and its body runs where the ancestor chain is live.
//
// Absence is a rendering answer, not an incident that stops the app: a required channel that nothing
// provides renders nothing for this subtree and says so once (one console line, one filed incident),
// and an optional one is simply `None`, which the component still runs with. That is why this element
// is not the panic placeholder: a missing provider is a wiring mistake the frame survives, while a
// placeholder stands for a body that actually unwound.

use super::imports::{
    note, CoreProps, Element, ElementNode, IncidentKind, Key, NodeId, ReconcileCtx, RefCell,
};

/// The thunk a deferred component's `build()` hands over: it runs the body, or names the required
/// channel that nothing provides.
type Deferred = Box<dyn FnOnce() -> Result<Element, &'static str>>;

/// What a `#[context]` component's `build()` hands the tree instead of a built body.
///
/// `Err` names the channel that was required and absent; the element settles to an empty element and
/// reports it, so one unwired component does not take the frame with it.
pub struct ContextualElement {
    identity: &'static str,
    build: RefCell<Option<Deferred>>,
    settled: RefCell<Option<Element>>,
}

impl ContextualElement {
    pub fn new(
        identity: &'static str,
        build: impl FnOnce() -> Result<Element, &'static str> + 'static,
    ) -> Self {
        Self {
            identity,
            build: RefCell::new(Some(Box::new(build))),
            settled: RefCell::new(None),
        }
    }

    /// Runs the body on first use and remembers what it produced.
    ///
    /// Settle-once rather than settle-every-reconcile: the body's hooks belong to the component's
    /// scope, and running it twice into the same node would file a second set under the same scope.
    fn settle(&self) -> Element {
        if let Some(settled) = self.settled.borrow().as_ref() {
            return settled.clone();
        }
        let built = match self.build.borrow_mut().take().map(|build| build()) {
            Some(Ok(element)) => element,
            Some(Err(missing)) => {
                note(
                    IncidentKind::Parse,
                    "context",
                    format!(
                        "`{}` declares `#[context]` on `{missing}`, which nothing above it provides",
                        self.identity
                    ),
                );
                tracing::error!(
                    component = self.identity,
                    channel = missing,
                    "nothing provides `{missing}` above `{}` — rendering nothing for this subtree",
                    self.identity,
                );
                Element::empty()
            }
            None => Element::empty(),
        };
        *self.settled.borrow_mut() = Some(built.clone());
        built
    }
}

impl ElementNode for ContextualElement {
    fn key(&self) -> Option<Key> {
        None
    }

    fn core_props(&self) -> &CoreProps {
        &CoreProps::ZERO
    }

    fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        self.settle().reconcile(ctx, existing)
    }
}
