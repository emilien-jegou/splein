// Responsibility: Proof that layout motion is declared by the container and inherited by its subtree.

use std::cell::RefCell;
use std::rc::Rc;

use super::super::foundation::{Key, Position, Transform};
use super::super::reactive::{ambient_guard, ReactiveRuntime};
use super::super::tree::router::SubscriberRouter;
use super::super::tree::{LayoutNode, NodeId, TreeArena};
use super::container_def::ContainerDef;
use super::element::Element;
use super::reconcile_ctx::ReconcileCtx;

/// One box. `None` for motion means "whatever my container says", which is the rule under test.
fn box_(key: Option<&str>, motion: Option<bool>, children: Vec<Element>) -> Element {
    Element::new(ContainerDef {
        camera: None,
        placement: Default::default(),
        self_align: None,
        self_justify: None,
        sharing: Default::default(),
        slot: Default::default(),
        #[cfg(feature = "devtools")]
        props: Vec::new(),
        key: key.map(Key::from),
        providers: Vec::new(),
        core: Default::default(),
        width: None,
        height: None,
        transform: Transform::IDENTITY,
        paint: Default::default(),
        layout: Default::default(),
        padding: Default::default(),
        clip: Default::default(),
        is_overlay: false,
        has_layer: false,
        scrollable: false,
        overscroll: 0.0,
        enter: None,
        exit: None,
        scroll_timeline: None,
        layout_id: None,
        layout_motion: motion,
        isolate_children: false,
        disabled: false,
        selected: false,
        aspect_ratio: None,
        presence: Default::default(),
        visible: true,
        hit_test: Default::default(),
        activation: Default::default(),
        cursor: None,
        accessibility: crate::a11y::Accessibility::default(),
        handlers: Default::default(),
        element_ref: None,
        portal_ref: None,
        bindings: Default::default(),
        child_segments: children
            .into_iter()
            .map(|child| super::children::ChildSegment::Static(vec![child]))
            .collect(),
        axes: None,
    })
}

/// Mounts `children` under a fresh root and hands back the arena and that root's child list.
fn mount(children: Vec<Element>) -> (Rc<RefCell<ReactiveRuntime>>, TreeArena, Vec<NodeId>) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let mut arena = TreeArena::default();
    let mut router = SubscriberRouter::new();
    let kids = {
        let _ambient = ambient_guard(&runtime);
        let mut ctx = ReconcileCtx::new(&runtime, &mut arena, &mut router);
        let root = ctx.insert(LayoutNode::default());
        ctx.reconcile_children(root, children);
        ctx.children(root)
    };
    (runtime, arena, kids)
}

/// Does this node glide? The style's own answer, as the layout pass reads it.
fn glides(arena: &TreeArena, id: NodeId) -> bool {
    arena.get(id).style.layout_motion
}

/// A container that declares `animate` makes its whole subtree glide — that is what a list wants to
/// say once, instead of every card having to say it: the container is the thing that knows a
/// reorder happened.
#[test]
fn a_declared_container_animates_its_subtree() {
    let (_runtime, arena, kids) = mount(vec![box_(
        Some("list"),
        Some(true),
        vec![
            box_(Some("card"), None, vec![box_(Some("title"), None, vec![])]),
            box_(Some("scrubber"), Some(false), vec![]),
        ],
    )]);
    let container = kids[0];
    let (card, opted_out) = {
        let children = arena.children(container);
        (children[0], children[1])
    };

    assert!(glides(&arena, container), "the declaration itself");
    assert!(
        glides(&arena, card),
        "a direct child inherits the container's answer"
    );
    assert!(
        glides(&arena, arena.children(card)[0]),
        "so does a grandchild, which never named it"
    );
    assert!(
        !glides(&arena, opted_out),
        "a box inside an animating subtree can still break out"
    );
}

/// Nothing declared anywhere means nothing glides: a layout pass measuring a box is a measurement,
/// and the motion has to be asked for by whoever owns the arrangement.
#[test]
fn an_undeclared_tree_still_jumps() {
    let (_runtime, arena, kids) = mount(vec![box_(
        Some("list"),
        None,
        vec![box_(Some("card"), None, vec![])],
    )]);
    assert!(!glides(&arena, kids[0]));
    assert!(!glides(&arena, arena.children(kids[0])[0]));

    // The declaration is inherited, not ambient: a sibling subtree that said nothing stays still.
    let (_runtime, arena, kids) = mount(vec![
        box_(Some("animating"), Some(true), vec![]),
        box_(Some("still"), None, vec![]),
    ]);
    assert!(glides(&arena, kids[0]));
    assert!(
        !glides(&arena, kids[1]),
        "one container's declaration reached another"
    );
}
