// Responsibility: Tests sampled inspector props, component manifests, and departure state.

use super::*;

#[test]
fn a_sampled_box_carries_its_applied_props_with_the_tie_marked() {
    use riode_core::dsl::AppliedProp;

    let mut arena = TreeArena::new();
    let mut root = LayoutNode::new(riode_core::tree::NodeKind::Group);
    root.absolute_rect = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(100.0)
        .height(100.0)
        .build();
    root.style.props = vec![
        AppliedProp {
            order: 10,
            name: "fill",
            tied: true,
        },
        AppliedProp {
            order: 10,
            name: "shadow",
            tied: true,
        },
        AppliedProp {
            order: 20,
            name: "after_children",
            tied: false,
        },
    ];
    let root_id = arena.insert(root);
    let mut bare = LayoutNode::new(riode_core::tree::NodeKind::Group);
    bare.absolute_rect = ResolvedRect::builder()
        .x(10.0)
        .y(10.0)
        .width(50.0)
        .height(50.0)
        .build();
    let bare_id = arena.insert(bare);
    arena.set_children(root_id, vec![bare_id]);

    let boxes = sample_boxes(
        &arena,
        root_id,
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(200.0)
            .height(200.0)
            .build(),
    );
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
    root.absolute_rect = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(100.0)
        .height(100.0)
        .build();
    root.component_owner = Some(ComponentOwner {
        type_name: "Mixer",
        instance: None,
        manifest: ARGS,
    });
    let root_id = arena.insert(root);
    let mut plain = LayoutNode::new(riode_core::tree::NodeKind::Group);
    plain.absolute_rect = ResolvedRect::builder()
        .x(10.0)
        .y(10.0)
        .width(50.0)
        .height(50.0)
        .build();
    let plain_id = arena.insert(plain);
    arena.set_children(root_id, vec![plain_id]);

    let boxes = sample_boxes(
        &arena,
        root_id,
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(200.0)
            .height(200.0)
            .build(),
    );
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
        rect: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(40.0)
            .height(20.0)
            .build(),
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
