// Single responsibility: Element reconciliation dispatch and reactive property evaluation.

use crate::dsl::element::Element;
use crate::dsl::reconcile_ctx::ReconcileCtx;
use crate::reactive::prop::Prop;
use crate::reactive::{Observer, ReactiveRuntime, SubscriberId};
use crate::tree::{DirtyFlags, NodeId};
use std::cell::RefCell;
use std::rc::Rc;

/// Self-contained reconciliation contract implemented by declarative elements.

#[tracing::instrument(skip_all)]
pub(crate) fn reconcile(ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>, element: Element) -> NodeId {
    element.reconcile(ctx, existing)
}

/// Replaces a single child slot of `parent` with a freshly built element.
///
/// The surgical primitive behind component-scoped reloads: only the named slot is
/// re-reconciled, so siblings keep their `NodeId`s, layout caches, and state.
#[derive(Clone, Copy)]
pub struct ChildSlot {
    pub parent: NodeId,
    pub slot: usize,
}

pub(crate) fn replace_child(ctx: &mut ReconcileCtx<'_>, slot: ChildSlot, element: Element) -> NodeId {
    let ChildSlot { parent, slot } = slot;
    let key = element.key();
    let mut children: Vec<NodeId> = ctx.children(parent);
    assert!(
        slot <= children.len(),
        "replace_child slot {slot} exceeds child count {}",
        children.len()
    );
    let child = if slot < children.len() {
        let old = children[slot];
        let id = reconcile(ctx, Some(old), element);
        if id != old {
            children[slot] = id;
            ctx.set_children(parent, children);
        }
        id
    } else {
        let id = reconcile(ctx, None, element);
        children.push(id);
        ctx.set_children(parent, children);
        id
    };
    ctx.set_key(key, child);
    ctx.mark_dirty(parent, DirtyFlags::MEASURE | DirtyFlags::LAYOUT);
    child
}

#[inline(always)]
pub fn evaluate_prop<T: Clone + 'static>(
    prop: &Option<Prop<T>>,
    sub: Option<SubscriberId>,
    runtime: &Rc<RefCell<ReactiveRuntime>>,
) -> Option<T> {
    let prop = prop.as_ref()?;
    if let Some(sub) = sub {
        if prop.is_dynamic() {
            let _observer =
                crate::reactive::runtime::ObserverGuard::push(runtime, Observer::Subscriber(sub));
            let val = prop.evaluate();
            return Some(val);
        }
    }
    Some(prop.evaluate())
}
