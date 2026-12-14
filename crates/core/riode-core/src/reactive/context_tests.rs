// Responsibility: Regression tests for context resolution across retained tree evaluation.

use super::{Ctx, ProviderValue, enter_node};
use super::super::imports::{LayoutNode, TreeArena};
use std::rc::Rc;

#[test]
fn evaluation_uses_a_provider_snapshot_without_borrowing_the_arena() {
    let context = Ctx::<u32>::new();
    let mut arena = TreeArena::new();
    let provider = arena.insert(LayoutNode::default());
    let consumer = arena.insert(LayoutNode::default());
    arena.set_children(provider, vec![consumer]);
    let reader: ProviderValue = Rc::new(|| Box::new(17_u32));
    arena.get_mut(provider).state.core.provided = Some(vec![(
        context.id,
        reader,
    )]);

    let _evaluation = enter_node(consumer, &arena);
    // This mutation used to alias the live shared reference recovered by Ctx::resolve.
    arena.get_mut(provider).state.core.provided = None;
    assert_eq!(context.resolve(), 17);
}

/// A context marker is a prop, so the shared read capability has to resolve it exactly as a
/// `Prop` read does: through the ambient node's retained provider chain.
#[test]
fn a_context_prop_reads_through_the_capability() {
    use super::super::imports::{IntoProp, SignalRead};

    let context = Ctx::<u32>::new();
    let mut arena = TreeArena::new();
    let provider = arena.insert(LayoutNode::default());
    let consumer = arena.insert(LayoutNode::default());
    arena.set_children(provider, vec![consumer]);
    let reader: ProviderValue = Rc::new(|| Box::new(17_u32));
    arena.get_mut(provider).state.core.provided = Some(vec![(context.id, reader)]);

    let prop = context.into_prop();
    let _evaluation = enter_node(consumer, &arena);
    assert_eq!(SignalRead::get(&prop), 17);
}

/// The other half: with no provider and no fallback, a context prop says so rather than reading
/// a stale or zero value.
#[test]
fn a_context_prop_without_a_provider_is_loud() {
    use super::super::imports::{IntoProp, TestProp};

    let prop = Ctx::<u32>::new().into_prop();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        TestProp::<u32>::evaluate(&prop)
    }));

    let message = outcome
        .err()
        .expect("a context read outside node evaluation must stop")
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default();
    assert!(
        message.contains("context read outside node evaluation"),
        "got: {message}"
    );
}
