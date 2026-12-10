// Responsibility: Proof that the DSL's `scoped` opens a provider before the subtree is constructed.

use std::cell::RefCell;
use std::rc::Rc;

use super::component::scoped;
use super::core_props::CoreProps;
use super::element::{Element, ElementNode};
use super::reconcile_ctx::ReconcileCtx;
use super::super::foundation::Key;
use super::super::reactive::context::Context;
use super::super::reactive::{ReactiveRuntime, Signal};
use super::super::tree::{LayoutNode, NodeId};

/// The smallest element a body can return: a scope's subject is *when* the body runs, not what it
/// builds, so a bare node keeps the probe about the scope.
struct Bare;

impl ElementNode for Bare {
    fn key(&self) -> Option<Key> {
        None
    }
    fn core_props(&self) -> &CoreProps {
        &CoreProps::ZERO
    }
    fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        existing.unwrap_or_else(|| ctx.insert(LayoutNode::default()))
    }
}

/// `scoped` is the DSL's spelling of a construction-time scope: the grant is live while `body`
/// builds, so a component inside it reads the value in its own body — no marker, no prop, and no
/// node evaluation standing in for construction order.
#[test]
fn scoped_makes_a_grant_live_while_the_body_builds() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = super::super::reactive::ambient_guard(&runtime);
    let context = Context::<String>::with_id("scoped_tests::theme");
    let grant = context.provide(Signal::new(Rc::clone(&runtime), "dark".to_string()));

    let seen = Rc::new(RefCell::new(String::new()));
    let read = Rc::clone(&seen);
    let element = scoped(&[grant], || {
        *read.borrow_mut() = context.get_now();
        Element::new(Bare)
    });

    assert_eq!(*seen.borrow(), "dark", "the body read the grant while it built");
    drop(element);
}

/// The scope is lexical, not a process-wide switch: once `scoped` returns, nothing is provided, so a
/// component built afterwards cannot read a grant that has gone out of scope.
#[test]
fn the_scope_closes_with_the_body() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = super::super::reactive::ambient_guard(&runtime);
    let context = Context::<String>::with_id("scoped_tests::closed");
    let grant = context.provide(Signal::new(Rc::clone(&runtime), "dark".to_string()));

    let _ = scoped(&[grant], || {
        let _ = context.get_now();
        Element::new(Bare)
    });

    let after = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| context.get_now()));
    assert!(after.is_err(), "the closed scope still served its grant");
}
