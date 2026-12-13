// Responsibility: Proof that the box a popup draws itself in paints above the page and its own
// backdrop paints under the content — the paint half of the claim `layout/overlay_tests.rs` proves for
// hits.

use super::imports::*;
use super::partition::Partition;
use super::{CompileRequest, CompileResult, CompileView};

const WINDOW: (f32, f32) = (400.0, 300.0);

fn boxed(w: f32, h: f32, x: f32, y: f32) -> LayoutNode {
    let mut node = LayoutNode::default();
    node.resolved_rect = ResolvedRect::new(x, y, w, h);
    node
}

/// A page with a menu over it: the popup's own box on the window, holding the backdrop it draws at
/// `z = -1` and the content laid out inside it. Written as `layout/overlay_tests.rs` and
/// `popup_overlay::backdrop` build it, so the order proved here is the order they get.
fn menu_over_a_page() -> (TreeArena, NodeId, NodeId, NodeId, NodeId) {
    let mut arena = TreeArena::new();
    arena.window = WINDOW;
    let root = arena.insert(boxed(WINDOW.0, WINDOW.1, 0.0, 0.0));

    let mut page = boxed(WINDOW.0, 200.0, 0.0, 0.0);
    page.style.clip = crate::foundation::ClipAxes::BOTH;
    let page_id = arena.insert(page);
    // A row of the page, so the page paints something of its own.
    let row = arena.insert(boxed(WINDOW.0, 40.0, 0.0, 0.0));
    arena.set_children(page_id, vec![row]);

    let mut marker = boxed(240.0, 180.0, 40.0, 44.0);
    marker.style.position = crate::foundation::Position::Fixed;
    marker.style.is_overlay = true;
    let marker_id = arena.insert(marker);

    // Exactly the fields `popup_overlay::backdrop` writes — no `is_overlay`, because
    // `paint_layer` lifts an overlay node to `z.max(OVERLAY)` and that would put this box back over
    // the content the negative level exists to hold it under.
    let mut backdrop = boxed(WINDOW.0, WINDOW.1, -40.0, -44.0);
    backdrop.style.position = crate::foundation::Position::Fixed;
    backdrop.style.z_index = crate::foundation::ZIndex::new(-1);
    let backdrop_id = arena.insert(backdrop);

    let content = arena.insert(boxed(240.0, 180.0, 0.0, 0.0));
    arena.set_children(marker_id, vec![backdrop_id, content]);
    arena.set_children(root, vec![page_id, marker_id]);
    (arena, root, marker_id, backdrop_id, content)
}

/// Where each node's paint lands in the scene stream: the chunk that owns it, in order. A later chunk
/// paints over an earlier one, so the index *is* the answer to "what is on top".
fn chunk_order(arena: &mut TreeArena, root: NodeId) -> Vec<Option<u64>> {
    let mut partition = Partition::default();
    let mut scene = Scene::new();
    let mut damage = crate::render::DamageRegion::new();
    CompileResult::compile(CompileRequest {
        arena,
        partition: &mut partition,
        root,
        scene: &mut scene,
        damage: &mut damage,
        view: CompileView {
            viewport: ResolvedRect::new(0.0, 0.0, WINDOW.0, WINDOW.1),
            resize_window: false,
            density: 1.0,
        },
    });
    scene.iter().map(|chunk| chunk.trace_owner).collect()
}

/// The backdrop is *painted* under the content, not merely hit-tested under it.
///
/// This is the half of the `z = -1` decision that a hit chain cannot answer: the chain reads the same
/// layering, so a box that paints over its menu would hit-test over it too — the two agreed, which is
/// why the bug looked correct from either side. Only the compiled stream says which one wins.
#[test]
fn the_backdrop_paints_before_the_content_it_sits_under() {
    let (mut arena, root, marker, backdrop, _content) = menu_over_a_page();
    let order = chunk_order(&mut arena, root);
    let at = |owner: NodeId| {
        order
            .iter()
            .position(|chunk| *chunk == Some(owner.packed()))
    };
    let backdrop_at = at(backdrop).expect("the backdrop paints in a chunk of its own");
    let marker_at = at(marker).expect("the popup's box paints in a chunk of its own");
    assert!(
        backdrop_at < marker_at,
        "the backdrop must paint first, and it lands at {backdrop_at} while the menu lands at \
         {marker_at}: {order:?}"
    );
}

/// And the whole popup — backdrop and all — paints after the page, which is what makes a menu a menu
/// rather than a decoration inside its trigger's box.
#[test]
fn the_whole_popup_paints_after_the_page() {
    let (mut arena, root, marker, backdrop, _content) = menu_over_a_page();
    let order = chunk_order(&mut arena, root);
    let page = arena.children(root)[0];
    let at = |owner: NodeId| {
        order
            .iter()
            .position(|chunk| *chunk == Some(owner.packed()))
    };
    let page_at = at(page).expect("the page paints in a chunk of its own");
    for (name, owner) in [("backdrop", backdrop), ("menu", marker)] {
        let owner_at = at(owner).expect("the box paints in a chunk of its own");
        assert!(
            owner_at > page_at,
            "the {name} paints at {owner_at}, the page at {page_at}: {order:?}"
        );
    }
}
