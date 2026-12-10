// Responsibility: Proofs of the accessible-tree model: sampling, pass-through, propagation.

use riode_core::a11y::{publish_focus, Accessibility, ControlState, Role};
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
                state: ControlState::default(),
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
                state: ControlState::default(),
            };
        });
    });

    let tree = sample_tree(&arena, root);
    assert!(tree.roots.is_empty(), "a skipped subtree announces nothing");
}

/// A node that draws nothing is not announced, and the flag is its own: an ancestor that stays
/// visible does not smuggle a hidden control into the tree. The predicate is the one the paint walk,
/// the hit chain and the focus walk share, so membership here cannot disagree with what the user can
/// see or reach.
#[test]
fn a_control_that_contributes_no_paint_is_not_announced() {
    let (arena, root) = arena_with(|arena, root| {
        let shown = child(arena, root);
        arena.edit_style(shown, |style| {
            style.accessibility = Accessibility {
                role: Some(Role::Button),
                label: Some("Shown".into()),
                tab_index: None,
                state: ControlState::default(),
            };
        });
        let hidden = arena.insert(LayoutNode::default());
        arena.set_children(root, vec![shown, hidden]);
        arena.edit_style(hidden, |style| {
            style.visible = false;
            style.accessibility = Accessibility {
                role: Some(Role::Button),
                label: Some("Hidden".into()),
                tab_index: None,
                state: ControlState::default(),
            };
        });
    });

    let tree = sample_tree(&arena, root);
    assert_eq!(
        tree.roots.len(),
        1,
        "a node that draws nothing was announced anyway"
    );
    assert_eq!(tree.roots[0].label.as_deref(), Some("Shown"));
}

/// The declaration on the window's own root reaches the client: a dialog or an application frame has
/// semantics of its own, and sampling started at its children.
#[test]
fn the_roots_own_semantics_are_projected() {
    let (arena, root) = arena_with(|arena, root| {
        arena.edit_style(root, |style| {
            style.accessibility = Accessibility {
                role: Some(Role::Button),
                label: Some("Window".into()),
                tab_index: None,
                state: ControlState::default(),
            };
        });
        child(arena, root);
    });

    let tree = sample_tree(&arena, root);
    assert_eq!(tree.roots.len(), 1);
    assert_eq!(tree.roots[0].label.as_deref(), Some("Window"));
    assert_eq!(tree.roots[0].role, Some(Role::Button));
}

/// The interaction state a control reports reaches the snapshot: this is what a client asks for when
/// it wants to know whether the box is checked, not only what it is called.
#[test]
fn a_controls_state_reaches_the_snapshot() {
    let (arena, root) = arena_with(|arena, root| {
        let checkbox = child(arena, root);
        arena.edit_style(checkbox, |style| {
            style.accessibility = Accessibility {
                role: Some(Role::Checkbox),
                label: Some("Share".into()),
                tab_index: None,
                state: ControlState {
                    disabled: true,
                    checked: Some(true),
                    value: Some("on".into()),
                    ..ControlState::default()
                },
            };
        });
    });

    let tree = sample_tree(&arena, root);
    let mut flat = Vec::new();
    tree.visit(|node| flat.push(node.state.clone()));
    assert_eq!(flat.len(), 1);
    assert!(flat[0].disabled);
    assert_eq!(flat[0].checked, Some(true));
    assert_eq!(flat[0].value.as_deref(), Some("on"));
}

/// Focus is projected from the publisher, not declared by the control: the sampler asks the router
/// what holds focus rather than reading a field a control could set and then never clear.
#[test]
fn focus_is_projected_from_the_publisher_not_declared() {
    let (arena, root) = arena_with(|arena, root| {
        let first = child(arena, root);
        arena.edit_style(first, |style| style.accessibility.label = Some("First".into()));
        let second = arena.insert(LayoutNode::default());
        arena.set_children(root, vec![first, second]);
        arena.edit_style(second, |style| style.accessibility.label = Some("Second".into()));
    });
    let (first, second) = (arena.children(root)[0], arena.children(root)[1]);

    let focused_labels = |tree: &super::AccessibilityTree| {
        let mut labels = Vec::new();
        tree.visit(|node| {
            if node.focused {
                labels.push(node.label.clone().unwrap_or_default());
            }
        });
        labels
    };

    assert!(focused_labels(&sample_tree(&arena, root)).is_empty(), "nothing published, nothing focused");

    publish_focus(Some(first));
    assert_eq!(focused_labels(&sample_tree(&arena, root)), vec!["First".to_owned()]);

    publish_focus(Some(second));
    assert_eq!(
        focused_labels(&sample_tree(&arena, root)),
        vec!["Second".to_owned()],
        "the previous node stayed focused after the router moved on"
    );

    publish_focus(None);
    assert!(focused_labels(&sample_tree(&arena, root)).is_empty(), "an unmounted focused node was still announced");
}
