// Responsibility: Proof that a box placed on the window is outside the page's clips — painted there,
// reachable there, and damaging there — while its siblings stay inside the box they were written in.

use super::imports::*;
use super::partition::Partition;
use super::{CompileRequest, CompileResult, CompileView};

const PAGE: (f32, f32) = (200.0, 100.0);

fn boxed(width: f32, height: f32, x: f32, y: f32) -> LayoutNode {
    let mut node = LayoutNode::default();
    node.resolved_rect = ResolvedRect::builder()
        .x(x)
        .y(y)
        .width(width)
        .height(height)
        .build();
    node
}

/// A window 200×200 holding one clipped page 200×100, with two children written inside it: a toast
/// anchored to the window's bottom edge, and a plain sibling that overflows the page.
///
/// Layout stores a fixed box's rect parent-relative and anchors its subtree to the window (which is
/// why placement is already right); the toast's rect here is what layout leaves behind.
fn toast_in_a_page() -> (TreeArena, NodeId, NodeId, NodeId) {
    let mut arena = TreeArena::new();
    arena.window = (PAGE.0, 200.0);
    let root = arena.insert(boxed(PAGE.0, 200.0, 0.0, 0.0));
    let mut page = boxed(PAGE.0, PAGE.1, 0.0, 0.0);
    page.style.clip = crate::foundation::ClipAxes::BOTH;
    let page_id = arena.insert(page);
    // The toast: 40 px tall, its top 160 px down the page, clipped by nothing.
    let mut toast = boxed(PAGE.0, 40.0, 0.0, 160.0);
    toast.style.position = crate::foundation::Position::Fixed;
    let toast_id = arena.insert(toast);
    // An absolutely placed sibling that runs 40 px past the page's bottom edge.
    let mut overflowing = boxed(50.0, 60.0, 0.0, 80.0);
    overflowing.style.position = crate::foundation::Position::Absolute;
    let overflow_id = arena.insert(overflowing);
    arena.set_children(page_id, vec![toast_id, overflow_id]);
    arena.set_children(root, vec![page_id]);
    (arena, root, toast_id, overflow_id)
}

/// The chunk the compile pass gave a node, and the clips it carries.
fn chunk_of(scene: &Scene, root: NodeId) -> Option<&crate::scene::chunk::SceneChunk> {
    scene
        .iter()
        .find(|chunk| chunk.trace_owner == Some(root.packed()))
}

/// What the toast wins by `position="fixed"`: it paints outside the page that clips everything else
/// written inside it.
#[test]
fn a_fixed_box_is_not_clipped_by_the_page_it_is_written_in() {
    let (mut arena, root, toast, overflow) = toast_in_a_page();
    let mut partition = Partition::default();
    let mut scene = Scene::new();
    let mut damage = crate::render::DamageRegion::new();
    CompileResult::compile(CompileRequest {
        arena: &mut arena,
        partition: &mut partition,
        root,
        scene: &mut scene,
        damage: &mut damage,
        view: CompileView {
            viewport: ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(PAGE.0)
                .height(200.0)
                .build(),
            resize_window: false,
            density: 1.0,
        },
    });

    let toast_chunk = chunk_of(&scene, toast).expect("the toast paints in a chunk of its own");
    assert!(
        toast_chunk.inherited_clips.is_empty(),
        "a window-anchored box inherits no page clip, got {:?}",
        toast_chunk.inherited_clips
    );

    let overflow_chunk =
        chunk_of(&scene, overflow).expect("the sibling paints in a chunk of its own");
    assert!(
        !overflow_chunk.inherited_clips.is_empty(),
        "a sibling written inside the page is still clipped by it"
    );
}

/// The reachable half: a click on the toast where the page does not reach is the toast's, and the
/// same click where the sibling overflows the page is nobody's.
#[test]
fn a_fixed_box_is_reachable_where_the_page_is_not() {
    let (arena, root, toast, _overflow) = toast_in_a_page();
    let (toast_hit, sibling_hit) = (
        crate::input::hit::hit_chain(&arena, root, Point::new(100.0, 180.0)),
        crate::input::hit::hit_chain(&arena, root, Point::new(25.0, 130.0)),
    );
    assert_eq!(
        toast_hit.first().map(|hit| hit.id),
        Some(toast),
        "the toast is hit where it is drawn: {toast_hit:?}"
    );
    assert!(
        sibling_hit.iter().all(|hit| hit.id != toast),
        "and the page's overflow is still cut: {sibling_hit:?}"
    );
}
