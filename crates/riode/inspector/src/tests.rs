// Responsibility: Unit tests for the inspector's pure decision logic.

use crate::model::{pick_at, sample_boxes, InspectedBox};
use crate::report;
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
            props: Vec::new(),
            manifest: &[],
            axes: Vec::new(),
            presence: None,
        },
        InspectedBox {
            rect: ResolvedRect::new(10.0, 10.0, 50.0, 50.0),
            role: "child".into(),
            fill: None,
            props: Vec::new(),
            manifest: &[],
            axes: Vec::new(),
            presence: None,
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
        props: Vec::new(),
        manifest: &[],
        axes: Vec::new(),
        presence: None,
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
        props: Vec::new(),
        manifest: &[],
        axes: Vec::new(),
        presence: None,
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
    use riode_core::input::KeyCode;

    #[test]
    fn the_chord_toggles_on_command_i() {
        let i = KeyCode::Char('i');
        assert!(inspector_toggle(&i, true));
        // Unmodified `i` is text, not a chord.
        assert!(!inspector_toggle(&i, false));
    }

    #[test]
    fn f12_toggles_without_a_character() {
        assert!(inspector_toggle(&KeyCode::Function(12), true));
        assert!(inspector_toggle(&KeyCode::Function(12), false));
    }

    #[test]
    fn other_keys_do_not_toggle() {
        let v = KeyCode::Char('v');
        assert!(!inspector_toggle(&v, true));
        assert!(!inspector_toggle(&KeyCode::Escape, true));
    }
}

/// The applied props reach the sampled box in `(ORDER, NAME)` order, with the ties marked.
///
/// A tie is the case the inspector exists for: two props from different crates can share an
/// `ORDER`, and then the *name* decides which paints last. The tag says nothing about it, so the
/// list — and the `*` — is the only place that decision is visible.
#[test]
fn a_sampled_box_carries_its_applied_props_with_the_tie_marked() {
    use riode_core::dsl::AppliedProp;

    let mut arena = TreeArena::new();
    let mut root = LayoutNode::new(riode_core::tree::NodeKind::Group);
    root.absolute_rect = ResolvedRect::new(0.0, 0.0, 100.0, 100.0);
    root.style.props = vec![
        AppliedProp { order: 10, name: "fill", tied: true },
        AppliedProp { order: 10, name: "shadow", tied: true },
        AppliedProp { order: 20, name: "after_children", tied: false },
    ];
    let root_id = arena.insert(root);
    let mut bare = LayoutNode::new(riode_core::tree::NodeKind::Group);
    bare.absolute_rect = ResolvedRect::new(10.0, 10.0, 50.0, 50.0);
    let bare_id = arena.insert(bare);
    arena.set_children(root_id, vec![bare_id]);

    let boxes = sample_boxes(&arena, root_id, ResolvedRect::new(0.0, 0.0, 200.0, 200.0));
    assert_eq!(
        crate::report::props(&boxes[0]),
        "(10, fill*) (10, shadow*) (20, after_children)",
        "the list survives sampling and the tie is marked"
    );
    assert_eq!(
        crate::report::props(&boxes[1]),
        "props none",
        "a box with no named props says so"
    );
}

/// The other half of a box's surface: the component arguments its `MANIFEST` publishes. Sampling reads
/// them off the node, so the report needs no per-component code and no name -> manifest table.
#[test]
fn a_sampled_box_carries_its_component_manifest() {
    use riode_core::dsl::component_manifest::ComponentArg;
    use riode_core::tree::node::ComponentOwner;

    const ARGS: &[ComponentArg] = &[
        ComponentArg {
            name: "volume",
            ty: "f32",
            default: Some("0.8"),
            children: false,
            expand: false,
            grammar: Some("number"),
        },
        ComponentArg {
            name: "children",
            ty: "Vec<Element>",
            default: None,
            children: true,
            expand: false,
            grammar: None,
        },
    ];

    let mut arena = TreeArena::new();
    let mut root = LayoutNode::new(riode_core::tree::NodeKind::Group);
    root.absolute_rect = ResolvedRect::new(0.0, 0.0, 100.0, 100.0);
    root.component_owner = Some(ComponentOwner {
        type_name: "Mixer",
        instance: None,
        manifest: ARGS,
    });
    let root_id = arena.insert(root);
    let mut plain = LayoutNode::new(riode_core::tree::NodeKind::Group);
    plain.absolute_rect = ResolvedRect::new(10.0, 10.0, 50.0, 50.0);
    let plain_id = arena.insert(plain);
    arena.set_children(root_id, vec![plain_id]);

    let boxes = sample_boxes(&arena, root_id, ResolvedRect::new(0.0, 0.0, 200.0, 200.0));
    assert_eq!(
        crate::report::manifest(&boxes[0]),
        "volume: f32 = 0.8 · children: Vec<Element> (children)",
        "the arguments and their defaults, as the component wrote them"
    );
    assert_eq!(
        crate::report::manifest(&boxes[1]),
        "manifest none",
        "a box that is not a component's root publishes nothing"
    );
}

/// A box that is going somewhere says where, how long, and whether the swap waits — and a box at rest
/// says nothing, because a readout that every hover carries is a readout nobody reads.
#[test]
fn a_departing_box_reports_its_pending_run_and_a_settled_one_reports_nothing() {
    use riode_core::tree::{PendingPresence, PresenceCompletion, PresencePhase};

    let mut box_ = InspectedBox {
        rect: ResolvedRect::new(0.0, 0.0, 40.0, 20.0),
        role: "Card".to_string(),
        fill: None,
        props: Vec::new(),
        manifest: &[],
        axes: Vec::new(),
        presence: None,
    };
    assert_eq!(report::presence(&box_), None, "a box at rest says nothing");

    box_.presence = Some(PendingPresence {
        phase: PresencePhase::Leaving,
        completion: PresenceCompletion::Clock,
        remaining: 0.1234,
        blocks: true,
    });
    assert_eq!(
        report::presence(&box_).as_deref(),
        Some("leaving 0.12s · clock · blocks the swap"),
        "the phase, the seconds and the branch the swap waits on",
    );

    box_.presence = Some(PendingPresence {
        phase: PresencePhase::Entering,
        completion: PresenceCompletion::Axes,
        remaining: 0.3,
        blocks: false,
    });
    assert_eq!(
        report::presence(&box_).as_deref(),
        Some("entering 0.30s · axes"),
        "an arrival holds nothing back, so it has nothing to add",
    );
}
