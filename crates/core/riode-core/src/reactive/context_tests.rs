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
