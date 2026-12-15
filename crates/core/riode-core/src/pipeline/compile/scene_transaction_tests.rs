// Responsibility: Proof that a compile that unwinds leaves the previous frame's scene published.

use std::sync::atomic::{AtomicBool, Ordering};

use super::super::super::foundation::{BlendMode, Chain, Geo, Needs, Pass, Space};
use super::imports::*;
use super::partition::Partition;
use super::{CompileRequest, CompileResult, CompileView};

/// Whether the panicking chain panics. A pass's body is what a chunk hash reads, so flipping this
/// makes the *second* compile panic after the first one succeeded — the frame pair the probe compares.
static BOOM: AtomicBool = AtomicBool::new(false);

/// A second flag, never set: the pass in the layer that has to compile *before* the failing one.
static ALWAYS_QUIET: AtomicBool = AtomicBool::new(false);

/// A pass that panics on demand, standing in for any node whose compile is the thing that failed: a
/// `GeoFn`, a pass's `params`, a chunk's lowering. It is read where the frame is measured (the chunk
/// hash), which is the earliest point a compile touches a paint chain.
struct Flag(&'static AtomicBool);

impl Pass for Flag {
    fn body(&self) -> &'static str {
        if self.0.load(Ordering::Acquire) {
            panic!("compile boom");
        }
        "fn flagged() -> vec4f { return vec4f(1.0); }"
    }
    fn param_lanes(&self) -> usize {
        1
    }
    fn params(&self, _geo: &Geo, _lanes: &mut [f32]) {}
    fn needs(&self) -> Needs {
        Needs::NONE
    }
    fn blend_mode(&self) -> BlendMode {
        BlendMode::Normal
    }
    fn space(&self) -> Space {
        Space::Linear
    }
}

fn boxed(x: f32, y: f32) -> LayoutNode {
    let mut node = LayoutNode::default();
    node.resolved_rect = ResolvedRect::builder()
        .x(x)
        .y(y)
        .width(40.0)
        .height(40.0)
        .build();
    node
}

/// A window with three layered children: the third's composite chain is [`Boom`], so a compile can
/// be made to fail *after* two of its siblings already emitted their chunks — the half-built frame
/// the item is about.
fn three_layers() -> (TreeArena, NodeId) {
    let mut arena = TreeArena::new();
    arena.window = (200.0, 200.0);
    let root = arena.insert(boxed(0.0, 0.0));
    let mut children = Vec::new();
    for index in 0..3 {
        let mut child = boxed(10.0, 10.0 + index as f32 * 50.0);
        child.style.has_layer = true;
        if index == 2 {
            // The isolated layer whose composite chain is the one that fails, and a stacking context
            // of its own so it compiles *after* the root's chunk: that ordering is what makes the
            // root's retention a write the abort has to undo.
            child.style.z_index = crate::foundation::ZIndex(1);
            child.style.paint.composite = Some(Chain::from_boxes(vec![Box::new(Flag(&BOOM))]));
        } else if index == 0 {
            // A quiet isolated layer before it: its chunk is emitted before the failing one, so the
            // frame the panic interrupts really is half-built.
            child.style.paint.composite =
                Some(Chain::from_boxes(vec![Box::new(Flag(&ALWAYS_QUIET))]));
        }
        children.push(arena.insert(child));
    }
    arena.set_children(root, children);
    (arena, root)
}

/// What a scene *is*, as far as the pixels are concerned: the chunks, their bounds and their length.
fn fingerprint(scene: &Scene) -> Vec<(Option<u64>, ResolvedRect, usize)> {
    scene
        .iter()
        .map(|chunk| (chunk.trace_owner, chunk.bounds, chunk.commands.len()))
        .collect()
}

fn compile(
    arena: &mut TreeArena,
    partition: &mut Partition,
    scene: &mut Scene,
    root: NodeId,
) -> CompileResult {
    let mut damage = crate::render::DamageRegion::new();
    CompileResult::compile(CompileRequest {
        arena,
        partition,
        root,
        scene,
        damage: &mut damage,
        view: CompileView {
            viewport: ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(200.0)
                .height(200.0)
                .build(),
            resize_window: false,
            density: 1.0,
        },
    })
}

/// The gate: the same tree compiled twice, panicking on the second, leaves the scene exactly as the
/// first frame left it. The alternative — the scene emptied at the top of the pass and filled in
/// place — leaves the chunks of the nodes that had compiled and none of the rest, describing a frame
/// that is half of two different moments.
#[test]
fn a_compile_that_panics_leaves_the_previous_frame_published() {
    // The flag, the incident registry and the boundary's label stack are process-wide, so the two
    // probes in this file cannot run beside each other — or beside any other test that files.
    let _serial = crate::runtime::incident::serial();
    let (mut arena, root) = three_layers();
    let mut partition = Partition::default();
    let mut scene = Scene::new();

    let _ = compile(&mut arena, &mut partition, &mut scene, root);
    let published = fingerprint(&scene);
    assert!(
        !published.is_empty(),
        "the first frame has to have painted something"
    );
    assert!(
        published.iter().any(|(_, _, commands)| *commands > 1),
        "and the chunk has to carry more than a marker, or a torn frame is invisible"
    );

    // What the aborted frame must not be allowed to keep: a retention write is a *frame* fact, so
    // the root's retained chunk has to still describe the frame that is on screen.
    let retained = arena
        .get(root)
        .state
        .scene
        .retained_chunk
        .as_ref()
        .map(|chunk| chunk.commands.len())
        .expect("the root keeps a retained chunk between frames");

    // A tree change the failing frame would have written into that retention — one more child, so
    // the root's chunk is a different stream — and the dirty flags that make the walk rebuild instead
    // of replaying (`resolve_replay` answers a clean context with its retained chunk, and a replay
    // cannot panic, which is why a panic needs nodes that recompute).
    let added = arena.insert(boxed(10.0, 210.0));
    let children: Vec<_> = arena
        .children(root)
        .into_iter()
        .chain(std::iter::once(added))
        .collect();
    arena.set_children(root, children);
    for node in std::iter::once(root).chain(arena.children(root)) {
        arena.mark_dirty(node, DirtyFlags::SUBTREE_DIRTY);
    }
    BOOM.store(true, Ordering::Release);
    let _ = compile(&mut arena, &mut partition, &mut scene, root);
    BOOM.store(false, Ordering::Release);

    // The panic was caught by the compile boundary and filed: without this the probe would also pass
    // on a frame that simply compiled twice.
    assert!(
        crate::runtime::incident::incidents()
            .iter()
            .any(|incident| format!("{incident:?}").contains("compile boom")),
        "the compile did not panic, so nothing was proven"
    );
    assert_eq!(
        fingerprint(&scene),
        published,
        "the frame that panicked left a scene that is not the one on screen"
    );
    assert_eq!(
        arena
            .get(root)
            .state
            .scene
            .retained_chunk
            .as_ref()
            .map(|chunk| chunk.commands.len()),
        Some(retained),
        "the aborted frame's retention outlived it"
    );
}

/// The frame after the failure is a normal frame: nothing about the transaction leaks into the next
/// compile — the half-built chunks are gone, not queued behind the new ones.
#[test]
fn the_frame_after_a_failure_compiles_clean() {
    let _serial = crate::runtime::incident::serial();
    let (mut arena, root) = three_layers();
    let mut partition = Partition::default();
    let mut scene = Scene::new();

    let _ = compile(&mut arena, &mut partition, &mut scene, root);
    let published = fingerprint(&scene);

    // Rebuilding means dropping the retained chunk of the node that owns the replay — the stacking
    // context at the root — which is what makes the next compile read the chains at all.
    arena.get_mut(root).state.scene.retained_chunk = None;
    drop(compile(&mut arena, &mut partition, &mut scene, root));
    // What the aborted frame must not be allowed to keep: the tree it would have described is the
    // one the frame before produced, and a retention write is a *frame* fact.
    let retained = arena
        .get(root)
        .state
        .scene
        .retained_chunk
        .as_ref()
        .map(|chunk| chunk.commands.len())
        .expect("the root keeps a retained chunk between frames");
    // A tree change the failing frame would have written into that retention.
    arena.get_mut(arena.children(root)[0]).resolved_rect = ResolvedRect::builder()
        .x(10.0)
        .y(10.0)
        .width(90.0)
        .height(90.0)
        .build();
    BOOM.store(true, Ordering::Release);
    let _ = compile(&mut arena, &mut partition, &mut scene, root);
    BOOM.store(false, Ordering::Release);

    let _ = compile(&mut arena, &mut partition, &mut scene, root);
    assert_eq!(
        fingerprint(&scene),
        published,
        "the recovered frame is the same frame"
    );
}
