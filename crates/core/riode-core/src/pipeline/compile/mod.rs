// Single responsibility: Compiles display list commands, tracking newly emitted vs cached work.

/// Outside dependencies, gathered for the passes beside this one — the module-boundary rule: a
/// pass reaches its crate-level imports through here, never through `crate::` from inside the
/// folder.
mod imports {
    pub(super) use crate::foundation::{LayerPaint, Point, ResolvedRect, Transform};
    #[cfg(test)]
    pub(super) use crate::foundation::{ClipAxes, Position, ZIndex};
    pub(super) use crate::render::DamageRegion;
    pub(super) use crate::runtime::frame_profile::component_work_span;
    pub(super) use crate::runtime::frame_trace;
    pub(super) use crate::scene::chunk::{InheritedClip, InheritedClips, SceneChunk};
    pub(super) use crate::scene::command::MaskCut;
    pub(super) use crate::scene::{LayerId, PaintContext, Scene, SceneCommand};
    pub(super) use crate::tree::node::PaintLayer;
    pub(super) use crate::tree::{DirtyFlags, LayoutNode, NodeId, TreeArena};
}

pub(crate) mod chunk_rule;
pub(crate) mod context;
pub(crate) mod counters;
pub(crate) mod emit;
pub(crate) mod hierarchy;
pub(crate) mod partition;
pub(crate) mod stacking;

use crate::foundation::{Point, ResolvedRect};
use crate::render::DamageRegion;
use crate::scene::chunk::InheritedClips;
use crate::scene::Scene;
use crate::tree::NodeId;
use crate::tree::TreeArena;
use context::compile_stacking_context;
use counters::CompileCounters;
use stacking::{StackFrame, StackWalk, StackingContext};

/// Result of display list compilation detailing new work vs cached work.
#[derive(Clone, Debug, Default)]
pub(crate) struct CompileResult {
    /// Newly compiled drawing commands emitted this frame.
    pub(crate) new_commands_emitted: usize,
    /// Cached display list scene chunks reused from prior frames.
    pub(crate) cached_chunks_reused: usize,
    /// Total stacking contexts evaluated.
    pub(crate) stacking_contexts_count: usize,
    /// Bounding rectangles of all stacking contexts.
    pub(crate) context_bounds: Vec<ResolvedRect>,
    /// Offscreen layers opened this frame (isolation only — plain material
    /// chains stamp direct and appear in `surface_draws` instead).
    pub(crate) layers_opened: usize,
    /// Direct `DrawSurface` stamps emitted this frame.
    pub(crate) surface_draws: usize,
}

/// Everything a compilation pass reads and writes, in one place.
///
/// The pass grew past what a positional call can say: `arena`, the retained [`partition::Partition`],
/// the subtree `root`, the `scene` it fills, the frame's `damage`, and the viewport intent. Named
/// fields keep a call site honest about which of the six it is passing.
pub(crate) struct CompileRequest<'a> {
    pub(crate) arena: &'a mut TreeArena,
    pub(crate) partition: &'a mut partition::Partition,
    pub(crate) root: NodeId,
    pub(crate) scene: &'a mut Scene,
    pub(crate) damage: &'a DamageRegion,
    pub(crate) view: CompileView,
}

/// Viewport intent for a compilation pass.
#[derive(Clone, Copy)]
pub(crate) struct CompileView {
    pub(crate) viewport: ResolvedRect,
    pub(crate) resize_window: bool,
    /// The surface's device scale factor — what a `px` in a paint property is measured against.
    /// It reaches the passes through `Geo::density`, because a coverage box that grew by the wrong
    /// half-width scissor-cuts the band it was grown for.
    pub(crate) density: f32,
}

impl CompileResult {
    /// Compiles tree arena state into display list scene chunks.
    ///
    /// `resize_window` is true while the viewport resized within the last few
    /// frames; leaves use it to reuse nearby-shape buckets instead of cold
    /// shaping at every new width.
    #[tracing::instrument(name = "compile_scene", skip_all)]
    pub(crate) fn compile(request: CompileRequest<'_>) -> Self {
        let (
            stacking_contexts_count,
            new_commands_emitted,
            cached_chunks_reused,
            context_bounds,
            counters,
        ) = compile_scene_instrumented(request);

        Self {
            new_commands_emitted,
            cached_chunks_reused,
            stacking_contexts_count,
            context_bounds,
            layers_opened: counters.layers_opened,
            surface_draws: counters.surface_draws,
        }
    }
}

/// Instrumented compilation executing stacking tree extraction and chunk generation.
pub(crate) fn compile_scene_instrumented(
    request: CompileRequest<'_>,
) -> (usize, usize, usize, Vec<ResolvedRect>, CompileCounters) {
    let CompileRequest {
        arena,
        partition,
        root,
        scene,
        damage,
        view,
    } = request;
    // The frame is built aside, so a panic anywhere below — a `GeoFn`, a pass's `params`, a chunk's
    // lowering — costs this frame and nothing else. `Scene::begin_compile` leaves the published list
    // alone; a `commit` swaps the new one in, and the unwind path abandons it and keeps last frame's
    // chunks, which is a coherent frame on screen rather than half of one.
    scene.begin_compile();
    let mut scratch = retention::FrameScratch::default();
    // The parts are re-borrowed into the closure, so the unwind path below still has the arena and
    // the scene it has to put back.
    let built = crate::runtime::panic::boundary("compile", || {
        fill_scene(
            CompileRequest {
                arena: &mut *arena,
                partition: &mut *partition,
                root,
                scene: &mut *scene,
                damage,
                view,
            },
            &mut scratch,
        )
    });
    match built {
        Ok(built) => {
            scratch.retention.commit();
            scene.commit_compile();
            built
        }
        Err(_) => {
            // The incident is filed and narrated by the boundary; this arm decides the aftermath:
            // the last frame the app could draw stays published, its nodes keep the chunks that
            // describe it, and the compile reports that it emitted nothing rather than pretending to
            // have a scene.
            scratch.retention.revert(arena);
            scene.abandon_compile();
            (0, 0, scene.len(), Vec::new(), CompileCounters::default())
        }
    }
}

/// The compile itself: the stacking walk, the chunk emission, and the instrumentation.
fn fill_scene(
    request: CompileRequest<'_>,
    scratch: &mut retention::FrameScratch,
) -> (usize, usize, usize, Vec<ResolvedRect>, CompileCounters) {
    let CompileRequest {
        arena,
        partition,
        root,
        scene,
        damage,
        view,
    } = request;
    let CompileView {
        viewport,
        resize_window,
        density,
    } = view;
    // The overlay pass and `clear` used to live here; both are the frame's *close* now
    // (`Scene::commit_compile`), because until the frame lands there is nothing to clear.
    arena.clear_unsettled_content();
    let root_z = arena.get(root).style.z_index.level();
    let mut root_stack = StackingContext::new(root, root_z, Point::ZERO);
    let mut stacking_contexts: usize = 1;
    let mut context_bounds: Vec<ResolvedRect> = Vec::new();
    let mut counters = CompileCounters::default();

    let root_tx = arena.get(root).effective_transform();
    let root_clips = InheritedClips::new();
    // The structural half of the walk is retained: `resolve` rebuilds it only when the tree's shape
    // changes, and `place` derives this frame's origins, bounds and clips from it. See
    // `partition.rs` for why the cache is keyed on a signature rather than on a dirty flag.
    let t_partition = std::time::Instant::now();
    partition.resolve(arena, root);
    let resolve_ns = t_partition.elapsed().as_nanos();
    // Before placement, not after the bake: a root the viewport cannot see is not worth a chunk, and
    // an offscreen bake is not replayable (`content_complete`), so paying for it every frame buys
    // nothing at all. This is the difference between a page costing its visible rows and costing
    // every row it has.
    let t_cull = std::time::Instant::now();
    let hidden = partition.cull(arena, viewport, &mut scratch.retention);
    let cull_ns = t_cull.elapsed().as_nanos();
    let t_place = std::time::Instant::now();
    partition.place(
        arena,
        &mut root_stack,
        StackFrame {
            parent_tx: root_tx,
            inherited: &root_clips,
        },
        &mut StackWalk {
            count: &mut stacking_contexts,
            bounds: &mut context_bounds,
        },
    );

    let partition_ns = t_partition.elapsed().as_nanos();
    let place_ns = t_place.elapsed().as_nanos();
    // Read after `resolve`, which is what consumes the touched set: this is how many nodes the
    // mutation doors handed out for the frame that just went by.
    let arena_shape_touched = arena.shape_touched();
    let t_walk = std::time::Instant::now();
    compile_stacking_context(
        arena,
        &root_stack,
        scene,
        damage,
        viewport,
        scratch,
        resize_window,
        density,
        &mut counters,
    );
    // The split a whole-tree compile hides: the retained partition's placement is O(roots) and the
    // chunk walk is O(commands), so a page that pays 28 ms in a stage that used to cost 2 ms has to
    // say which of the two grew. Read with `chunks`, because that is the unit both are priced in.
    crate::runtime::frame_trace::event(
        "compile.split",
        format_args!(
            "epoch={:?} touched={} partition_ns={} resolve_ns={} cull_ns={} place_ns={} walk_ns={} replay_ns={} \
             fresh_ns={} chunks={} contexts={} hidden={} replayed={} culled={} \
             denied=dirty:{} clips:{} stale:{} incomplete:{}",
            partition.epoch(),
            arena_shape_touched,
            partition_ns,
            resolve_ns,
            cull_ns,
            place_ns,
            t_walk.elapsed().as_nanos(),
            counters.replay_ns,
            counters.fresh_ns,
            scene.len(),
            stacking_contexts,
            hidden,
            counters.chunks_replayed,
            counters.culled_chunks,
            counters.denied_dirty,
            counters.denied_clips,
            counters.denied_stale,
            counters.denied_incomplete,
        ),
    );
    // Per-frame compile ground truth: what re-emitted vs replayed, and what
    // surface the renderer will be handed. Paired with the damage-plan
    // lines this is the full per-frame pipeline story in one log.
    tracing::debug!(
        "riode: compile fresh_chunks={} cached={} commands={} layers={} mat_draws={} damage_rects={} shifts={}",
        scene.iter().filter(|c| c.fresh).count(),
        scratch.cached_chunks,
        scratch.new_commands,
        counters.layers_opened,
        counters.surface_draws,
        damage.rects().len(),
        damage.scroll_shifts().len(),
    );
    for (index, chunk) in scene.iter().enumerate() {
        crate::runtime::frame_trace::event(
            "compile.chunk",
            format_args!(
                "index={index} owner={:?} bounds={:?} fresh={} complete={} commands={}",
                chunk.trace_owner,
                chunk.bounds,
                chunk.fresh,
                chunk.content_complete,
                chunk.commands.len(),
            ),
        );
    }
    (
        stacking_contexts,
        scratch.new_commands,
        scratch.cached_chunks,
        context_bounds,
        counters,
    )
}

#[path = "retention.rs"]
mod retention;

#[cfg(test)]
#[path = "content_dirty_tests.rs"]
mod content_dirty_tests;

#[cfg(test)]
#[path = "fixed_tests.rs"]
mod fixed_tests;

#[cfg(test)]
#[path = "overlay_order_tests.rs"]
mod overlay_order_tests;

#[cfg(test)]
#[path = "scene_transaction_tests.rs"]
mod scene_transaction_tests;
