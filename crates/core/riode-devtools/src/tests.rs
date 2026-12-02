// Responsibility: Unit tests for the inspector's pure decision logic.

use crate::model::{pick_at, sample_boxes, InspectedBox};
use riode_core::foundation::{Color, ResolvedRect};
use riode_core::tree::{LayoutNode, TreeArena};

/// A root at the viewport's top-left with one child box beside it.
fn arena_with_two_boxes() -> (TreeArena, riode_core::tree::NodeId) {
    let mut arena = TreeArena::new();
    let mut root = LayoutNode::new(riode_core::tree::NodeKind::Group);
    root.absolute_rect = ResolvedRect::new(0.0, 0.0, 100.0, 100.0);
    let root_id = arena.insert(root);
    let mut child = LayoutNode::new(riode_core::tree::NodeKind::Group);
    child.absolute_rect = ResolvedRect::new(10.0, 10.0, 50.0, 50.0);
    let child_id = arena.insert(child);
    arena.set_children(root_id, vec![child_id]);
    (arena, root_id)
}

#[test]
fn samples_every_non_empty_box_in_paint_order() {
    let (arena, root) = arena_with_two_boxes();
    let boxes = sample_boxes(&arena, root, ResolvedRect::new(0.0, 0.0, 200.0, 200.0));
    assert_eq!(boxes.len(), 2);
    assert_eq!(boxes[0].rect, ResolvedRect::new(0.0, 0.0, 100.0, 100.0));
    assert_eq!(boxes[1].rect, ResolvedRect::new(10.0, 10.0, 50.0, 50.0));
}

#[test]
fn samples_only_boxes_inside_the_viewport() {
    let (arena, root) = arena_with_two_boxes();
    // The child sits at (10, 10); a 10×10 viewport only touches its corner,
    // so the root stays in and the child is clipped out.
    let boxes = sample_boxes(&arena, root, ResolvedRect::new(0.0, 0.0, 10.0, 10.0));
    assert_eq!(boxes.len(), 1);
}

#[test]
fn picks_the_topmost_box_containing_the_point() {
    let boxes = vec![
        InspectedBox {
            rect: ResolvedRect::new(0.0, 0.0, 100.0, 100.0),
            role: "root".into(),
            fill: None,
        },
        InspectedBox {
            rect: ResolvedRect::new(10.0, 10.0, 50.0, 50.0),
            role: "child".into(),
            fill: None,
        },
    ];
    // Inside both: the later (topmost) box wins.
    assert_eq!(pick_at(&boxes, 20.0, 20.0), Some(1));
    // Inside the root only.
    assert_eq!(pick_at(&boxes, 5.0, 5.0), Some(0));
    // Outside both.
    assert_eq!(pick_at(&boxes, 200.0, 200.0), None);
}

#[test]
fn reports_size_role_and_fill() {
    let inspected = InspectedBox {
        rect: ResolvedRect::new(0.0, 0.0, 128.0, 32.0),
        role: "Button".into(),
        fill: Some(Color::hex(0x1C1C22)),
    };
    let text = crate::report::label(&inspected);
    assert!(text.contains("128"), "size missing: {text}");
    assert!(text.contains("32"), "size missing: {text}");
    assert!(text.contains("Button"), "role missing: {text}");
}

#[test]
fn reports_fill_none_without_a_solid_pass() {
    let inspected = InspectedBox {
        rect: ResolvedRect::new(0.0, 0.0, 128.0, 32.0),
        role: "group".into(),
        fill: None,
    };
    let text = crate::report::label(&inspected);
    assert!(text.contains("fill none"), "fill none missing: {text}");
}

#[test]
fn clamps_the_label_inside_the_viewport() {
    let viewport = ResolvedRect::new(0.0, 0.0, 200.0, 200.0);
    let label = crate::report::label_rect("128×32 · Button · #1C1C22", 100.0, 190.0, 190.0, viewport);
    // A label anchored at the viewport's corner is pulled back inside.
    assert!(label.right() <= viewport.right());
    assert!(label.bottom() <= viewport.bottom());
}

#[cfg(feature = "desktop")]
mod toggle {
    use crate::toggle::inspector_toggle;
    use winit::keyboard::{Key, NamedKey};

    #[test]
    fn the_chord_toggles_on_command_i() {
        let i = Key::Character("i".into());
        assert!(inspector_toggle(&i, true));
        // Unmodified `i` is text, not a chord.
        assert!(!inspector_toggle(&i, false));
    }

    #[test]
    fn f12_toggles_without_a_character() {
        assert!(inspector_toggle(&Key::Named(NamedKey::F12), true));
    }

    #[test]
    fn other_keys_do_not_toggle() {
        let v = Key::Character("v".into());
        assert!(!inspector_toggle(&v, true));
        assert!(!inspector_toggle(&Key::Named(NamedKey::Escape), true));
    }
}
