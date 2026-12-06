// Responsibility: Proofs of the accessible-tree model: sampling, pass-through, propagation.

use riode_core::a11y::{Accessibility, Role};
use riode_core::tree::{LayoutNode, TreeArena};

use super::sample_tree;

/// Builds an arena: one root plus the given children, returned as the root id.
fn arena_with(children: impl FnOnce(&mut TreeArena, riode_core::tree::NodeId)) -> (TreeArena, riode_core::tree::NodeId) {
    let mut arena = TreeArena::new();
    let root = arena.insert(LayoutNode::default());
    children(&mut arena, root);
    (arena, root)
}

/// Inserts one child under `parent` and returns its id.
fn child(arena: &mut TreeArena, parent: riode_core::tree::NodeId) -> riode_core::tree::NodeId {
    let id = arena.insert(LayoutNode::default());
    arena.set_children(parent, vec![id]);
    id
}

#[test]
fn a_labelled_button_produces_role_and_label_on_the_right_node() {
    let (arena, root) = arena_with(|arena, root| {
        let plain = child(arena, root);
        let button = child(arena, plain);
        arena.edit_style(button, |style| {
            style.accessibility = Accessibility {
                role: Some(Role::Button),
                label: Some("Close dialog".into()),
                tab_index: Some(0),
            };
        });
    });

    let tree = sample_tree(&arena, root);
    let mut flat = Vec::new();
    tree.visit(|node| flat.push((node.label.clone(), node.role)));
    assert_eq!(
        flat,
        vec![(Some("Close dialog".into()), Some(Role::Button))],
        "the plain container dissolved; only the button is announced"
    );
}

#[test]
fn updates_propagate_to_the_next_sample() {
    let (mut arena, root) = arena_with(|arena, root| {
        let box_ = child(arena, root);
        arena.edit_style(box_, |style| style.accessibility.label = Some("Old".into()));
    });

    let before = sample_tree(&arena, root);
    assert_eq!(before.roots[0].label.as_deref(), Some("Old"));

    let id = arena.children(root)[0];
    arena.edit_style(id, |style| style.accessibility.label = Some("New".into()));

    let after = sample_tree(&arena, root);
    assert_eq!(after.roots[0].label.as_deref(), Some("New"));
    assert_ne!(before, after, "the snapshot follows the declaration");
}

#[test]
fn an_invisible_subtree_is_not_announced() {
    let (arena, root) = arena_with(|arena, root| {
        let outer = child(arena, root);
        arena.edit_style(outer, |style| style.visible = false);
        let labelled = child(arena, outer);
        arena.edit_style(labelled, |style| {
            style.accessibility = Accessibility {
                role: Some(Role::Checkbox),
                label: Some("Hidden".into()),
                tab_index: None,
            };
        });
    });

    let tree = sample_tree(&arena, root);
    assert!(tree.roots.is_empty(), "a skipped subtree announces nothing");
}
