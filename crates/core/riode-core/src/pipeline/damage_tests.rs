// Responsibility: Proof that a scroll blit cannot carry the one box a page's scroll does not apply to —
// a `fixed` node written inside the scrolled content — while a box that really does travel is still
// left to the blit.

//! A shift is applied by moving *every* pixel inside the shift's clip, which is only correct if
//! everything inside it moved by that delta. A `position="fixed"` box written inside the scrolled
//! content is the exception the engine itself states: it is anchored to the window, so the page
//! travelling under it is not its business (`Position::is_fixed`, which is also why
//! `escapes_ancestor_clips` withholds its ancestors' clips). It has no dirt on the frame the page
//! scrolls, so before this the blit displaced it and nothing put it back.
//!
//! Both tests are two frames of one page: the first banks every box's painted bounds (the compile
//! pass's own `last_painted_bounds`, fringe and all), the second moves the content and takes the shift
//! path. One rule, asserted from both sides — the invariant box is damaged, and the box that travels is
//! not, because repainting everything inside a scroll would be the blit's whole point thrown away.

use super::super::imports::*;
use super::{DamageOptions, DamagePlan};

use crate::foundation::{ClipAxes, Position};

const VIEWPORT: (f32, f32) = (200.0, 200.0);
const CONTENT: (f32, f32) = (200.0, 400.0);

/// A scrolled page holding one box written inside it, and the ids a test reads.
struct Page {
    arena: TreeArena,
    root: NodeId,
    content: NodeId,
    child: NodeId,
}

/// A window holding a scroll viewport whose content is taller than it, with one child written inside
/// that content.
fn page(child: impl FnOnce(ResolvedRect) -> LayoutNode) -> Page {
    let mut arena = TreeArena::new();
    arena.window = VIEWPORT;
    let root = arena.insert(LayoutNode::default());
    let mut viewport = LayoutNode::default();
    viewport.resolved_rect = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(VIEWPORT.0)
        .height(VIEWPORT.1)
        .build();
    viewport.style.clip = ClipAxes::BOTH;
    viewport.style.scrollable = true;
    let viewport_id = arena.insert(viewport);
    let mut content = LayoutNode::default();
    content.resolved_rect = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(CONTENT.0)
        .height(CONTENT.1)
        .build();
    let content_id = arena.insert(content);
    let child_id = arena.insert(child(
        ResolvedRect::builder()
            .x(0.0)
            .y(160.0)
            .width(CONTENT.0)
            .height(40.0)
            .build(),
    ));
    arena.set_children(content_id, vec![child_id]);
    arena.set_children(viewport_id, vec![content_id]);
    arena.set_children(root, vec![viewport_id]);
    Page {
        arena,
        root,
        content: content_id,
        child: child_id,
    }
}

/// The frame that banks every box's painted bounds — the layout path, walked whole.
fn first_frame(page: &mut Page) {
    DamagePlan::compute(
        &mut page.arena,
        page.root,
        Vec::new(),
        &[],
        DamageOptions {
            laid_out: true,
            scale_factor: 1.0,
        },
    );
}

/// The frame after a scroll: the content's slot moved, and it is dirty for a scroll and nothing else,
/// which is the frame that takes the shift path rather than a relayout.
fn scrolled_frame(page: &mut Page, dy: f32) -> Vec<ResolvedRect> {
    let content = page.arena.get_mut(page.content);
    content.resolved_rect = ResolvedRect::builder()
        .x(content.resolved_rect.x)
        .y(dy)
        .width(CONTENT.0)
        .height(CONTENT.1)
        .build();
    content.state.core.dirty = DirtyFlags::SCROLL;
    let plan = DamagePlan::compute(
        &mut page.arena,
        page.root,
        Vec::new(),
        &[page.content],
        DamageOptions {
            laid_out: false,
            scale_factor: 1.0,
        },
    );
    assert_eq!(
        plan.region.scroll_shifts().len(),
        1,
        "the frame is a blit, so this is the path the test is about",
    );
    plan.region.rects().to_vec()
}

/// Some damage rect covers `area`, so a frame that repaints what it is told puts it back.
fn covers(rects: &[ResolvedRect], area: ResolvedRect) -> bool {
    rects.iter().any(|rect| {
        rect.x <= area.x
            && rect.y <= area.y
            && rect.x + rect.width >= area.x + area.width
            && rect.y + rect.height >= area.y + area.height
    })
}

/// The box is written inside the scrolled content and anchored to the window: the page moves under
/// it, and it does not move — so the blit is not allowed to be the last word about its pixels.
#[test]
fn a_fixed_box_inside_the_scrolled_content_is_repainted_when_the_page_moves() {
    let mut page = page(|rect| {
        let mut node = LayoutNode::default();
        node.resolved_rect = rect;
        node.style.position = Position::Fixed;
        node
    });
    first_frame(&mut page);
    let toast = page.arena.get(page.child).resolved_rect;
    let rects = scrolled_frame(&mut page, -12.0);
    assert!(
        covers(&rects, toast),
        "a fixed box does not move with the page, so damage must cover it: {rects:?}",
    );
}

/// The same box *without* `fixed`: it travels with the page, the blit moves it, and the frame has
/// nothing to repaint over it — which is what makes the test above about the rule rather than about
/// scrolling.
#[test]
fn a_box_that_travels_with_the_page_is_left_to_the_blit() {
    let mut page = page(|rect| {
        let mut node = LayoutNode::default();
        node.resolved_rect = rect;
        node
    });
    first_frame(&mut page);
    let plain = page.arena.get(page.child).resolved_rect;
    let rects = scrolled_frame(&mut page, -12.0);
    assert!(
        !covers(&rects, plain),
        "a box that moved with the page needs no repaint of its own: {rects:?}",
    );
}
