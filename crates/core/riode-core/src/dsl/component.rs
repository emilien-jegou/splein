// Responsibility: Component lifecycle contracts, context Provider element, and ambient hook scopes.

use crate::dsl::core_props::CoreProps;
pub use crate::dsl::element::{Element, ElementNode, IntoElement};
use crate::dsl::reconcile_ctx::ReconcileCtx;
use crate::foundation::Key;
use crate::reactive::Cx;
use crate::tree::{LayoutNode, NodeId};
use riode_macros::component;
use std::cell::RefCell;
use std::rc::Rc;

pub trait Component {
    fn render(self) -> Element;
}

pub struct ComponentElement<C: Component>(pub C);

impl<C: Component> IntoElement for ComponentElement<C> {
    fn into_element(self) -> Element {
        self.0.render()
    }
}

pub fn component<C: Component>(comp: C) -> Element {
    comp.render()
}

#[component]
pub fn Provider(data: crate::reactive::context::Data, children: Vec<Element>) -> impl IntoElement {
    Element::new(ProviderElement { data, children })
}

struct ProviderElement {
    data: crate::reactive::context::Data,
    children: Vec<Element>,
}

impl ElementNode for ProviderElement {
    fn key(&self) -> Option<Key> {
        None
    }
    fn core_props(&self) -> &CoreProps {
        &CoreProps::ZERO
    }
    fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        let id = existing.unwrap_or_else(|| ctx.insert(LayoutNode::default()));
        let provided = vec![(self.data.id(), self.data.reader())];
        ctx.node_mut(id).state.core.provided = Some(provided);
        let _descent = crate::reactive::context_scope::enter_descent(
            ctx.arena().get(id).state.core.provided.as_ref().unwrap(),
        );
        ctx.reconcile_children(id, self.children.clone());
        id
    }
}

/// Builds a subtree under a live scope: the grants are provided **while** `body` runs, so a
/// component inside it reads them at construction time (`Ctx::get_now`, `use_service`) instead
/// of binding a marker into a prop and waiting for a node evaluation.
///
/// This is the counterpart to [`Provider`], and the difference is *when* the value is live. A
/// `Provider` is an element: it establishes its grant at reconcile, after its children have been
/// built, which is why a plain prop read of a marker is the eager path's answer. `scoped` opens the
/// grant before the children are constructed, so a body can hold a service — an input controller, a
/// focus scope — for its whole life:
///
/// ```ignore
/// view! {
///     { scoped(&[Data::held(controller)], || view! { <Editor/> }) }
/// }
/// ```
///
/// The scope is lexical and panic-safe: it closes when `body` returns or unwinds, so a grant cannot
/// outlive the subtree it was opened for.
pub fn scoped<T: IntoElement>(
    grants: &[crate::reactive::context::Data],
    body: impl FnOnce() -> T,
) -> Element {
    crate::reactive::context_scope::in_scope(grants, || body().into_element())
}

pub fn component_scope<T: IntoElement>(body: impl FnOnce() -> T) -> Element {
    let cx = Cx::expect_current();
    // A component panic costs the component and its children, never the app: the
    // built element is dropped with the unwind, so nothing below it mounts.
    match crate::runtime::panic::boundary("component", || cx.enter(body)) {
        Ok(built) => built.into_element(),
        // No line here: the boundary that caught the panic already printed its incident block,
        // and a second rendering of one event is what the block replaces. This arm decides the
        // aftermath — the component becomes a panic surface — and stops.
        Err(incident) => crate::runtime::panic::placeholder(&incident),
    }
}

#[bon::builder]
pub fn component_scope_named<T: IntoElement>(
    path: &'static str,
    source_file: &'static str,
    manifest: &'static [crate::dsl::component_manifest::ComponentArg],
    body: impl FnOnce() -> T,
) -> Element {
    component_scope_named_in()
        .cx(Cx::expect_current())
        .path(path)
        .source_file(source_file)
        .manifest(manifest)
        .body(body)
        .call()
}

/// [`component_scope_named`] for a body that runs where no ambient `Cx` is left: a `#[context]`
/// component is built at reconcile, so the context of the body that *built* it is carried in rather
/// than looked up. Everything else — the panic boundary, the instance note, the scope capture — is
/// the same work, which is why this is one function with two doors.
#[bon::builder]
pub fn component_scope_named_in<T: IntoElement>(
    cx: Cx,
    path: &'static str,
    source_file: &'static str,
    manifest: &'static [crate::dsl::component_manifest::ComponentArg],
    body: impl FnOnce() -> T,
) -> Element {
    let instance = Rc::new(RefCell::new(None));
    let instance_for_body = Rc::clone(&instance);
    // The scope the body runs in, captured where the body is entered: the boundary reconciles the
    // element the body returned, which is after the scope is gone, and a removal needs the scope
    // (that is how it finds `use_exit`'s departure).
    let built_in = Rc::new(RefCell::new(None));
    let built_in_for_body = Rc::clone(&built_in);
    let scoped = || {
        if let Some(scope) = crate::reactive::hooks::current_scope() {
            let rendered = scope.instance.to_rc_str();
            *instance_for_body.borrow_mut() = Some(Rc::clone(&rendered));
            *built_in_for_body.borrow_mut() = Some(scope.instance.clone());
            crate::runtime::instances::note_build(Box::from(&*rendered), path, source_file);
        }
        body()
    };
    let measure = crate::runtime::component_metrics::enabled();
    let _profile_span = if crate::runtime::frame_profile::enabled() {
        let label = format!("component::{path}/build");
        Some(tracing::info_span!("component", bench_label = label.as_str()).entered())
    } else {
        None
    };
    let started = measure.then(std::time::Instant::now);
    // The path is the label, so an incident names the component rather than
    // "a component": `component "Card"` in the chain.
    let result = crate::runtime::panic::boundary(path, || cx.enter_named(path, scoped));
    if let Some(started) = started {
        crate::runtime::component_metrics::record(path, started.elapsed());
    }
    match result {
        Ok(built) => Element::new(NamedComponentBoundary {
            path,
            manifest,
            instance: instance.borrow().clone(),
            scope: built_in.borrow().clone(),
            inner: built.into_element(),
            mounted: std::cell::Cell::new(None),
        }),
        Err(incident) => crate::runtime::panic::placeholder(&incident),
    }
}

struct NamedComponentBoundary {
    path: &'static str,
    /// The component's own argument list, stowed on the node it owns — see
    /// [`ComponentOwner::manifest`](crate::tree::node::ComponentOwner).
    manifest: &'static [crate::dsl::component_manifest::ComponentArg],
    instance: Option<Rc<str>>,
    scope: Option<crate::reactive::scope_identity::ScopeIdentity>,
    inner: Element,
    /// The node this description was first reconciled into, so a second placement can be reported.
    ///
    /// A description seats its hook scope while it is *built* (`component_scope` → `Cx::enter`), so
    /// reconciling one `Rc` into two parents makes two nodes that share one set of signals. That cannot
    /// be repaired here — the state already exists by the time this runs — but it can be named, which is
    /// the difference between "a list lost a row" and "you mounted one element twice".
    mounted: std::cell::Cell<Option<NodeId>>,
}

impl ElementNode for NamedComponentBoundary {
    fn key(&self) -> Option<Key> {
        self.inner.key()
    }

    fn core_props(&self) -> &CoreProps {
        self.inner.0.core_props()
    }

    fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        let owner = crate::tree::node::ComponentOwner {
            type_name: self.path,
            instance: self.instance.clone(),
            manifest: self.manifest,
        };
        let _component_reconcile_span =
            crate::runtime::frame_profile::component_work_span(Some(&owner), "reconcile");
        let id = self.inner.reconcile(ctx, existing);
        // A rebuild reconciles the same description into the same node, which is the normal case and
        // must stay quiet. A *second* live node is a second placement of one description.
        if let Some(first) = self.mounted.get() {
            if first != id && ctx.is_valid(first) {
                crate::runtime::incident::note(
                    crate::runtime::incident::IncidentKind::Placement,
                    "component_scope",
                    format!(
                        "component \"{}\" is mounted twice from one element (nodes {} and {}), so \
                         both placements share one hook scope: build the content per placement with \
                         `Children`, or give each its own element",
                        self.path,
                        first.packed(),
                        id.packed()
                    ),
                );
            }
        }
        self.mounted.set(Some(id));
        ctx.node_mut(id).component_owner = Some(owner);
        // The scope the body ran in is the one thing a removal needs and the tree cannot derive:
        // it files the component's hook state, its effects and its `use_exit` departure. Stamped
        // through the ctx verb so the runtime's node count moves with it.
        ctx.set_owner_scope(id, self.scope.clone());
        id
    }
}

pub fn panic_message(payload: &Box<dyn std::any::Any + Send>) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic payload".to_string())
}
