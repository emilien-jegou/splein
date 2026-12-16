// Responsibility: Proof that two sessions on one thread cannot act on each other's nodes — the
// acceptance check for "independent sessions cannot interfere".

//! Every mechanism here was a thread-local, and every one of them reasoned the same way: the UI is
//! single-threaded, so one thread is one session. That is an argument about *execution* being
//! serialized, not about *there being one window*, and each queue's entries were bare ids — an index
//! and a generation, with no owner to tell two trees apart. Two sessions with colliding ids therefore
//! resolved each other's work: an event dispatched into the wrong tree, a selection span restored
//! onto a stranger's row, a box forgotten because a different window asked.
//!
//! These tests are deliberately adversarial rather than representative: they build the collision,
//! because a collision is the only case that can distinguish "owned" from "thread-local by luck".

use super::super::dsl::{ContainerDef, Element};
use super::super::foundation::{Key, Size, Sizing};
use super::super::input::selection::ContentSpan;
use super::super::tree::{LayoutNode, NodeId, NodeKind, TreeArena};
use super::Engine;

/// Two trees whose nodes carry the *same* ids, which is what makes the collision real.
///
/// Returns each tree with its child, because the ids being equal is the point and it is asserted at
/// the call site rather than assumed.
fn colliding_arenas() -> (TreeArena, NodeId, TreeArena, NodeId) {
    let build = || {
        let mut arena = TreeArena::new();
        let root = arena.insert(LayoutNode::new(NodeKind::Group));
        let child = arena.insert(LayoutNode::new(NodeKind::Group));
        arena.set_children(root, vec![child]);
        (arena, child)
    };
    let (first, first_child) = build();
    let (second, second_child) = build();
    (first, first_child, second, second_child)
}

#[test]
fn a_span_remembered_in_one_tree_is_not_restored_in_another() {
    let (mut first, _, mut second, _) = colliding_arenas();
    let key = Key::from("row-7");
    let span = ContentSpan::new(2, 9);

    first.selection_memory_mut().remember(key.clone(), span);

    assert_eq!(
        second.selection_memory_mut().take(&key),
        None,
        "the other window's tree never saw that selection"
    );
    assert_eq!(
        first.selection_memory_mut().take(&key),
        Some(span),
        "and the tree that filed it still has it"
    );
}

#[test]
fn a_deferred_forget_belongs_to_the_tree_that_queued_it() {
    let (mut first, collided, mut second, other) = colliding_arenas();
    assert_eq!(collided, other, "the arenas collide");

    first.forget_queue().push(collided);
    super::super::layout::forget::drain(&mut second);

    assert!(
        !second.get(collided).forget_layout,
        "the second window's box was not forgotten by the first window's request"
    );
    assert_eq!(
        first.forget_queue().take().len(),
        1,
        "and the request is still waiting for its own layout pass"
    );
}

#[test]
fn a_deferred_focus_request_belongs_to_the_tree_that_queued_it() {
    let (first, collided, mut second, _) = colliding_arenas();

    first.focus_queue().push(collided);

    assert!(
        second.focus_queue().take().is_empty(),
        "the second window has nothing queued"
    );
    assert_eq!(
        first.focus_queue().take(),
        vec![collided],
        "the request waits for the dispatch that queued it"
    );
}

#[test]
fn a_dropped_tree_takes_its_pending_work_with_it() {
    let (first, collided, _second, _) = colliding_arenas();
    let forget = first.forget_queue();
    let focus = first.focus_queue();
    forget.push(collided);
    focus.push(collided);

    drop(first);

    assert!(forget.take().is_empty(), "a dropped session queues nothing");
    assert!(focus.take().is_empty(), "for either queue");
}

/// A plain box with a key and one fixed dimension, built by hand: this crate has no `view!` macro.
fn boxed(
    key: &'static str,
    width: Option<f32>,
    height: Option<f32>,
    children: Vec<Element>,
) -> Element {
    let def = ContainerDef {
        camera: None,
        placement: Default::default(),
        self_align: None,
        self_justify: None,
        sharing: Default::default(),
        slot: Default::default(),
        #[cfg(feature = "devtools")]
        props: Vec::new(),
        key: Some(Key::from(key)),
        providers: Vec::new(),
        core: Default::default(),
        width: width.map(|w| Sizing::of(Size::Fixed(w))),
        height: height.map(|h| Sizing::of(Size::Fixed(h))),
        transform: super::super::foundation::Transform::IDENTITY,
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
        layout_motion: None,
        isolate_children: false,
        disabled: false,
        selected: false,
        aspect_ratio: None,
        presence: Default::default(),
        visible: true,
        hit_test: Default::default(),
        activation: Default::default(),
        cursor: None,
        accessibility: Default::default(),
        handlers: Default::default(),
        element_ref: None,
        portal_ref: None,
        bindings: Default::default(),
        child_segments: vec![super::super::dsl::ChildSegment::Static(children)],
        axes: None,
    };
    Element::new(def)
}

/// A window with one slab of `width` in it.
///
/// The slab cannot be the root: a root box is sized by the window, so the width it declares would be
/// the assertion instead of the subject.
fn window(width: f32) -> Element {
    boxed(
        "shell",
        None,
        None,
        vec![boxed("slab", Some(width), Some(20.0), Vec::new())],
    )
}

#[test]
#[ntest::timeout(30_000)]
fn two_engines_answer_for_their_own_tree_and_their_own_scale() {
    let mut first = Engine::headless(200, 100);
    first.mount(window(10.0));
    first.advance(1.0 / 60.0);
    first.frame();

    let mut second = Engine::headless(200, 100);
    second.mount(window(40.0));
    second.advance(1.0 / 60.0);
    second.frame();

    let a = first.rect(Key::from("slab")).expect("the first slab");
    let b = second.rect(Key::from("slab")).expect("the second slab");
    assert_eq!(a.width, 10.0);
    assert_eq!(b.width, 40.0, "the same key names a different box per tree");

    // Density is the second session's business. Before the engine carried its own ratio, this
    // write changed the number *every* window read.
    second.set_scale_factor(2.0);
    assert_eq!(first.scale_factor(), 1.0, "the first window's ratio stands");
    assert_eq!(second.scale_factor(), 2.0);
}

#[test]
#[ntest::timeout(30_000)]
fn a_first_session_still_works_after_a_second_one_runs() {
    // The last-active-runtime shortcut is the hazard: creating, driving and dropping a second engine
    // must leave the first one's handles working. It must *not* let the second engine write the
    // first's signals — that is the boundary, and `ambient.rs` rejects it by epoch.
    let first_runtime = std::rc::Rc::new(std::cell::RefCell::new(
        super::super::reactive::ReactiveRuntime::new(),
    ));
    let mut first = Engine::with_runtime()
        .runtime(std::rc::Rc::clone(&first_runtime))
        .root(window(10.0))
        .width(200)
        .height(100)
        .call();
    first.advance(1.0 / 60.0);
    first.frame();
    let counter = first.signal(0u32);

    {
        let mut second = Engine::headless(200, 100);
        second.mount(window(40.0));
        second.advance(1.0 / 60.0);
        second.frame();
    }

    first.guard(|| counter.set(99));
    assert_eq!(
        first.guard(|| counter.get()),
        99,
        "the first session's signal is still readable and writable"
    );
    first.advance(1.0 / 60.0);
    first.frame();
    assert_eq!(
        first.rect(Key::from("slab")).map(|r| r.width),
        Some(10.0),
        "and its tree still answers for itself"
    );
}

/// Density is a per-session fact, not the last one written.
///
/// An element builder sizes an intrinsic bitmap from `foundation::scale_factor()`, and it runs with
/// no engine handle in scope — which is why the ratio was published process-wide and why the second
/// window's density re-sized the first window's bitmaps. The reader now resolves the session that is
/// building, and the process value is only the fallback for code with no window at all.
#[test]
#[ntest::timeout(30_000)]
fn each_window_sizes_its_assets_at_its_own_density() {
    use super::super::foundation::scale_factor;

    let mut first = Engine::headless(200, 100);
    first.mount(window(10.0));
    first.set_scale_factor(2.0);
    first.advance(1.0 / 60.0);
    first.frame();

    let mut second = Engine::headless(200, 100);
    second.mount(window(10.0));
    second.set_scale_factor(1.0);
    second.advance(1.0 / 60.0);
    second.frame();

    // Building under one engine reads that engine's ratio, whatever the other one did last.
    assert_eq!(first.guard(scale_factor), 2.0);
    assert_eq!(second.guard(scale_factor), 1.0);

    // And the first window changing density cannot move the second one's answer.
    first.set_scale_factor(3.0);
    assert_eq!(second.guard(scale_factor), 1.0);
    assert_eq!(first.guard(scale_factor), 3.0);
}
