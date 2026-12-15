// Responsibility: Proof that the box a popup draws itself in paints after the page and that its own
// backdrop paints before the content — the paint half of what `layout/overlay_tests.rs` proves for hits
// and geometry, over the same realised tree.

use super::super::super::dsl::popup_overlay::probe;
use super::imports::*;
use super::partition::Partition;
use super::{CompileRequest, CompileResult, CompileView};

const WINDOW: (f32, f32) = (400.0, 300.0);

/// Where each node's paint lands in the scene stream, in order. A later chunk paints over an earlier
/// one, so the index *is* the answer to "what is on top" — the one thing a hit chain cannot tell you,
/// because a box that paints over its neighbour also hit-tests over it and the two agree.
fn chunk_order(window: &mut probe::Window) -> Vec<Option<u64>> {
    window.arena.window = WINDOW;
    let mut partition = Partition::default();
    let mut scene = Scene::new();
    let mut damage = crate::render::DamageRegion::new();
    CompileResult::compile(CompileRequest {
        arena: &mut window.arena,
        partition: &mut partition,
        root: window.root,
        scene: &mut scene,
        damage: &mut damage,
        view: CompileView {
            viewport: ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(WINDOW.0)
                .height(WINDOW.1)
                .build(),
            resize_window: false,
            density: 1.0,
        },
    });
    scene.iter().map(|chunk| chunk.trace_owner).collect()
}

/// The index of `owner`'s chunk in the stream.
fn at(order: &[Option<u64>], owner: NodeId) -> usize {
    order
        .iter()
        .position(|chunk| *chunk == Some(owner.packed()))
        .expect("the box paints in a chunk of its own")
}

/// The backdrop is *painted* under the content, not merely hit-tested there.
///
/// This is the half of the `z = -1` decision that nothing else answers. The first attempt at this fix
/// kept `is_overlay` on the backdrop, and `paint_layer` lifts an overlay node to `z.max(OVERLAY)` — so
/// the negative level did nothing at all while the hit chain, whose tree happened to omit the flag,
/// reported success. The stream is the only witness that both agree with the screen.
#[test]
fn the_backdrop_paints_before_the_content_it_sits_under() {
    let mut window = probe::menu();
    let order = chunk_order(&mut window);
    let backdrop = window
        .backdrop
        .expect("a dismissible menu carries its backdrop");
    let backdrop_at = at(&order, backdrop);
    let menu_at = at(&order, window.marker);
    assert!(
        backdrop_at < menu_at,
        "the backdrop must paint first, and it lands at {backdrop_at} while the menu lands at \
         {menu_at}: {order:?}"
    );
}

/// And the whole popup — backdrop and all — paints after the page, which is what makes a menu a menu
/// rather than a decoration inside its trigger's box. The backdrop is a `Below` child of the popup's
/// own context, so it is behind the menu *inside* that context and still in front of the page.
#[test]
fn the_whole_popup_paints_after_the_page() {
    let mut window = probe::menu();
    let order = chunk_order(&mut window);
    let page_at = at(&order, window.page);
    let backdrop = window
        .backdrop
        .expect("a dismissible menu carries its backdrop");
    for (name, owner) in [("backdrop", backdrop), ("menu", window.marker)] {
        let owner_at = at(&order, owner);
        assert!(
            owner_at > page_at,
            "the {name} paints at {owner_at}, the page at {page_at}: {order:?}"
        );
    }
}
