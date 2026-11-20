// Responsibility: Component lifecycle contracts, context Provider element, and ambient hook scopes.

use riode_macros::component;
use crate::dsl::cleanup::clean_orphaned_children;
use crate::dsl::core_props::CoreProps;
pub use crate::dsl::element::{Element, ElementNode, IntoElement};
use crate::dsl::reconcile_children::reconcile_children;
use crate::foundation::Key;
use crate::reactive::{Cx, ReactiveRuntime};
use crate::tree::{LayoutNode, NodeId, SubscriberRouter, TreeArena};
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

pub trait IntoSplice {
    fn splice_into(self, out: &mut Vec<Element>);
}

impl<T: IntoElement> IntoSplice for T {
    fn splice_into(self, out: &mut Vec<Element>) { out.push(self.into_element()); }
}

impl IntoSplice for Vec<Element> {
    fn splice_into(self, out: &mut Vec<Element>) { out.extend(self); }
}

pub fn view_child(expr: impl IntoSplice) -> Vec<Element> {
    let mut out = Vec::new();
    expr.splice_into(&mut out);
    out
}

#[component]
pub fn Provider(
    grant: crate::reactive::context::Provided,
    children: Vec<Element>,
) -> impl IntoElement {
    Element::new(ProviderElement { grant, children })
}

struct ProviderElement {
    grant: crate::reactive::context::Provided,
    children: Vec<Element>,
}

impl ElementNode for ProviderElement {
    fn key(&self) -> Option<Key> { None }
    fn core_props(&self) -> &CoreProps { &CoreProps::ZERO }
    fn reconcile(&self, runtime: &Rc<RefCell<ReactiveRuntime>>, arena: &mut TreeArena, router: &mut SubscriberRouter, existing: Option<NodeId>) -> NodeId {
        let id = existing.unwrap_or_else(|| arena.insert(LayoutNode::default()));
        clean_orphaned_children(runtime, arena, router, id);
        let node = arena.get_mut(id);
        node.state.core.provided = Some(vec![(self.grant.id(), self.grant.reader())]);
        let _descent = crate::reactive::context::enter_descent(node.state.core.provided.as_ref().unwrap());
        reconcile_children(runtime, arena, router, id, self.children.clone());
        id
    }
}

pub fn component_scope<T: IntoElement>(body: impl FnOnce() -> T) -> Element {
    let cx = Cx::expect_current();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.enter(body))) {
        Ok(built) => built.into_element(),
        Err(payload) => {
            tracing::error!("riode: component body panicked ({}); mounting blank element", panic_message(&payload));
            Element::empty()
        }
    }
}

pub fn component_scope_named<T: IntoElement>(
    path: &'static str,
    source_file: &'static str,
    body: impl FnOnce() -> T,
) -> Element {
    let cx = Cx::expect_current();
    let scoped = || {
        if let Some(scope) = crate::reactive::hooks::current_scope() {
            crate::hot_reload::registry::note_build(Box::<str>::from(&*scope.instance), path, source_file);
        }
        body()
    };
    let measure = crate::runtime::component_metrics::enabled();
    let started = measure.then(std::time::Instant::now);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        cx.enter_named(path, scoped)
    }));
    if let Some(started) = started {
        crate::runtime::component_metrics::record(path, started.elapsed());
    }
    match result {
        Ok(built) => built.into_element(),
        Err(payload) => {
            tracing::error!("riode: component `{path}` panicked ({}); mounting blank element", panic_message(&payload));
            Element::empty()
        }
    }
}

pub fn panic_message(payload: &Box<dyn std::any::Any + Send>) -> String {
    payload.downcast_ref::<&str>().map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic payload".to_string())
}
