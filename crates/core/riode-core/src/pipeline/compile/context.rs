// Single responsibility: Stacking context traversal and cached chunk culling against damage.

use super::imports::*;
use super::counters::CompileCounters;
use super::hierarchy::compile_node_hierarchy;
use super::retention::FrameScratch;
use super::stacking::StackingContext;

struct ReplayState {
    replay: Option<SceneChunk>,
    clean: bool,
    clips_match: bool,
    stale: bool,
    complete: bool,
}

impl ReplayState {
    /// Whether retention had a chunk this frame could have used, before the viewport question.
    ///
    /// The four flags on their own: a chunk that passes all of them and still did not replay was
    /// culled for being outside the window, which is a different fact from being unusable.
    fn cached(&self) -> bool {
        self.clean && self.clips_match && !self.stale && self.complete
    }

    /// Books this context against one of the counters, first refusal reason first.
    ///
    /// The order is the order `resolve_replay` tests them, so the counter a page reports is the
    /// reason the first check that refused it names, not the last one it happened to survive.
    fn account(&self, counters: &mut CompileCounters) {
        if self.replay.is_some() {
            counters.chunks_replayed += 1;
        } else if self.cached() {
            counters.culled_chunks += 1;
        } else if !self.clean {
            counters.denied_dirty += 1;
        } else if !self.clips_match {
            counters.denied_clips += 1;
        } else if self.stale {
            counters.denied_stale += 1;
        } else {
            counters.denied_incomplete += 1;
        }
    }
}

fn resolve_replay(arena: &TreeArena, ctx: &StackingContext, viewport: ResolvedRect) -> ReplayState {
    let node_state = &arena.get(ctx.node_id).state;
    // The chunk's own stream, not its subtree: a change inside a child chunk moves no command of
    // this one, and the child re-bakes on its own gate (`DirtyFlags::CONTENT_DIRTY`).
    let clean = !node_state.core.dirty.contains(DirtyFlags::CONTENT_DIRTY);
    let clips_match = node_state
        .scene
        .retained_chunk
        .as_ref()
        .is_some_and(|c| c.inherited_clips == ctx.inherited_clips);
    let stale = node_state
        .scene
        .retained_chunk
        .as_ref()
        .is_some_and(|cached| {
            cached.has_glyph_runs && (ctx.abs_origin != cached.abs_origin || !cached.settled)
        });
    let complete = node_state
        .scene
        .retained_chunk
        .as_ref()
        .is_none_or(|cached| cached.content_complete);
    let replay = if clean && clips_match && !stale && complete {
        node_state
            .scene
            .retained_chunk
            .as_ref()
            .map(|cached| {
                let mut replay = cached.clone();
                replay.abs_origin = ctx.abs_origin;
                replay.bounds = node_state.paint.subtree_bounds;
                replay.fresh = false;
                replay
            })
            .filter(|replay| replay.bounds.overlaps(&viewport))
    } else {
        None
    };
    ReplayState {
        replay,
        clean,
        clips_match,
        stale,
        complete,
    }
}

/// Recursively compiles hierarchical stacking contexts in strict painter's z-order.
#[allow(clippy::too_many_arguments, clippy::only_used_in_recursion)]
pub(crate) fn compile_stacking_context(
    arena: &mut TreeArena,
    ctx: &StackingContext,
    scene: &mut Scene,
    damage: &DamageRegion,
    viewport: ResolvedRect,
    scratch: &mut FrameScratch,
    resize_window: bool,
    density: f32,
    counters: &mut CompileCounters,
) {
    let replay_state = resolve_replay(arena, ctx, viewport);
    replay_state.account(counters);
    trace_context(arena, ctx, &replay_state);
    let replay = replay_state.replay;

    compile_contexts(
        &ctx.negative_z,
        arena,
        scene,
        damage,
        viewport,
        scratch,
        resize_window,
        density,
        counters,
    );

    match replay {
        Some(replay) => {
            let t = std::time::Instant::now();
            super::hierarchy::settle_replayed(arena, ctx.node_id);
            scene.push_chunk(replay);
            scratch.cached_chunks += 1;
            counters.replay_ns += t.elapsed().as_nanos() as u64;
        }
        None => {
            let t = std::time::Instant::now();
            compile_fresh_chunk(
                arena,
                ctx,
                scene,
                viewport,
                scratch,
                resize_window,
                density,
                counters,
            );
            counters.fresh_ns += t.elapsed().as_nanos() as u64;
        }
    }

    compile_contexts(
        &ctx.positive_z,
        arena,
        scene,
        damage,
        viewport,
        scratch,
        resize_window,
        density,
        counters,
    );
}

/// The same traversal, for one z-list of a context: negative z below it, positive z above it.
///
/// Painter's order is the reason the two lists are walked at all; keeping the walk in one place
/// is what stops the two calls from drifting in argument order.
#[allow(clippy::too_many_arguments)]
fn compile_contexts(
    contexts: &[Box<StackingContext>],
    arena: &mut TreeArena,
    scene: &mut Scene,
    damage: &DamageRegion,
    viewport: ResolvedRect,
    scratch: &mut FrameScratch,
    resize_window: bool,
    density: f32,
    counters: &mut CompileCounters,
) {
    for context in contexts {
        compile_stacking_context(
            arena,
            context.as_ref(),
            scene,
            damage,
            viewport,
            scratch,
            resize_window,
            density,
            counters,
        );
    }
}

/// One `compile.context` trace line: why this context was, or was not, served from its chunk.
fn trace_context(arena: &TreeArena, ctx: &StackingContext, replay_state: &ReplayState) {
    if !frame_trace::enabled() {
        return;
    }
    let key = arena
        .get(ctx.node_id)
        .key
        .as_ref()
        .map(|key| key.as_str())
        .unwrap_or("-");
    frame_trace::event(
        "compile.context",
        format_args!(
            "node={} key={} cached={} clean={} clips_match={} stale={} complete={} bounds={:?}",
            ctx.node_id.packed(),
            key,
            replay_state.replay.is_some(),
            replay_state.clean,
            replay_state.clips_match,
            replay_state.stale,
            replay_state.complete,
            arena.get(ctx.node_id).state.paint.subtree_bounds,
        ),
    );
}

/// Compiles one context from scratch, and retains the chunk for the next frame's replay.
#[allow(clippy::too_many_arguments)]
fn compile_fresh_chunk(
    arena: &mut TreeArena,
    ctx: &StackingContext,
    scene: &mut Scene,
    viewport: ResolvedRect,
    scratch: &mut FrameScratch,
    resize_window: bool,
    density: f32,
    counters: &mut CompileCounters,
) {
    let t_fresh = std::time::Instant::now();
    let mut chunk = scene.new_chunk(
        arena.get(ctx.node_id).state.paint.subtree_bounds,
        ctx.abs_origin,
    );
    chunk.trace_owner = Some(ctx.node_id.packed());
    let cmd_start = chunk.commands.len();

    // Placement-time clips, not content: the chunk stream is origin-relative,
    // so ancestor clips are stored absolute and applied by the consumer around
    // the placed stream. This is what lets a moved chunk reuse its encoding.
    chunk.inherited_clips = ctx.inherited_clips.clone();

    compile_node_hierarchy(
        arena,
        ctx.node_id,
        &mut chunk,
        viewport,
        Transform::from_translation(ctx.abs_origin.x, ctx.abs_origin.y),
        true,
        resize_window,
        density,
        counters,
        // Nothing above this root: it owns its chunk, and a band in its parent is emitted in the
        // parent's chunk, which paints before this one.
        false,
    );

    // Rebase to chunk-local: the root offset becomes (0,0), placement travels
    // in `abs_origin` + `placement` instead of the stream. A chunk with no anchor
    // in its stream cannot be placed this way; it stays uncacheable and says so,
    // which is cheaper than a cache entry pointing at the wrong geometry.
    if !chunk.rebase_to_local() {
        tracing::warn!(
            target: "riode::scene",
            node = ?ctx.node_id,
            "chunk stream has no origin offset to rebase: it will not be cached"
        );
    }
    chunk.fresh = true;
    // Drawing commands only: chunk framing (push/pop state) is per-chunk overhead,
    // not work, and must not move when a subtree is culled.
    scratch.new_commands += chunk.commands[cmd_start..]
        .iter()
        .filter(|c| c.is_drawing())
        .count();

    if frame_trace::enabled() {
        frame_trace::event(
            "compile.fresh",
            format_args!(
                "node={} ns={} commands={} children={}",
                ctx.node_id.packed(),
                t_fresh.elapsed().as_nanos(),
                chunk.commands.len(),
                arena.children(ctx.node_id).len(),
            ),
        );
    }
    // Retention is a fact about the frame that owns this chunk, so it publishes with the scene and
    // not before: the previous value is kept here so an unwind that abandons the frame puts it back.
    scratch.retention.publish(arena, ctx.node_id, chunk.clone());
    if chunk.bounds.overlaps(&viewport) {
        scene.push_chunk(chunk);
    } else {
        counters.culled_chunks += 1;
    }
}
