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
    pub(super) use crate::scene::{LayerId, PaintContext, Scene, SceneCommand};
    pub(super) use crate::tree::node::PaintLayer;
    pub(super) use crate::tree::{DirtyFlags, LayoutNode, NodeId, TreeArena};
}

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
    let CompileView {
        viewport,
        resize_window,
    } = view;
    scene.clear();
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
    partition.resolve(arena, root);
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
    let (mut new_commands, mut cached_chunks) = (0, 0);

    compile_stacking_context(
        arena,
        &root_stack,
        scene,
        damage,
        viewport,
        &mut new_commands,
        &mut cached_chunks,
        resize_window,
        &mut counters,
    );
    // Per-frame compile ground truth: what re-emitted vs replayed, and what
    // surface the renderer will be handed. Paired with the damage-plan
    // lines this is the full per-frame pipeline story in one log.
    tracing::debug!(
        "riode: compile fresh_chunks={} cached={} commands={} layers={} mat_draws={} damage_rects={} shifts={}",
        scene.iter().filter(|c| c.fresh).count(),
        cached_chunks,
        new_commands,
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
        new_commands,
        cached_chunks,
        context_bounds,
        counters,
    )
}

#[cfg(test)]
#[path = "fixed_tests.rs"]
mod fixed_tests;
