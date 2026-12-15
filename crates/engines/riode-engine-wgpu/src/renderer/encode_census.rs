// Responsibility: Counts and timings for what one frame's encoding actually does.

//! Where a frame's encoding time goes, counted at the handful of places that do the work.
//!
//! The workload baseline showed a frosted card costing roughly a millisecond of encoding per frame
//! and could say nothing about which millisecond. This exists to answer that, and it is diagnostic:
//! the counters are a thread-local cell incremented only while `enabled`, so the shipped path pays one
//! relaxed load per pass, and a renderer that never turns it on pays nothing else.
//!
//! Counts are cheap enough to keep always-on when enabled; the three timers cost two `Instant::now()`
//! calls each, so they are gated behind the same flag rather than measured always.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use super::imports::counts;

/// What one frame's encoding did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EncodeCensus {
    /// Render passes begun, of every kind.
    pub passes: u32,
    /// Of those, the ones spent building backdrop pyramid levels.
    pub pyramid_passes: u32,
    /// Render passes opened for a layer's own content.
    ///
    /// Counted apart from `passes` because a frame's cost is per pass and the mix says which kind
    /// to attack: a content pass is unavoidable work, a composite pass is a quad, and a chain pass
    /// is spent on scratch a fused group does not need.
    pub layer_passes: u32,
    /// Render passes opened to composite a finished layer onto its parent.
    pub composite_passes: u32,
    /// Layer snapshots copied out of a parent target.
    pub copies: u32,
    /// Backdrops read from a snapshot the frame already held: the numerator beside `copies`,
    /// and what makes pooled reuse a measurement rather than a claim (II.2.3).
    pub capture_joins: u32,
    /// Draw calls issued, of every kind that submits geometry or a blit.
    ///
    /// The denominator II.8 needs: a merge or an instance is only a win against a number, and
    /// the number is how many draws the frame actually issues.
    pub draws: u32,
    /// Draws the plan absorbed into another draw, of the kinds it may merge.
    ///
    /// The numerator II.8 needs, and the reason a single draw count is not enough: the batching
    /// already merges base quads, glyph runs and image draws, and merges nothing that carries its
    /// own uniforms. One number alone would read as "no batching" for a frame made of cards.
    pub merged: u32,
    /// Draws that a bindless lane would have merged and the per-draw texture kept apart.
    ///
    /// The counterfactual beside `merged`: the plan's key hashes the atlas page or the image
    /// bind, so two glyph runs on different pages — or two images — cannot join however alike
    /// they are otherwise. Zero would mean bindless buys nothing on this frame; the number is
    /// what it would buy, in draws.
    pub texture_blocked: u32,
    /// Draws an instance lane would have merged, and the per-element path did not: material
    /// surfaces of the same program and payload whose only difference is where they sit.
    ///
    /// The third counterfactual, and the one that bounds the ordinary UI case — a page of cards of
    /// one style. Zero means the frame's surfaces are all distinct programs and the lane would buy
    /// nothing; the number is what it would buy, in draws.
    pub instance_blocked: u32,
    /// Ops a retained chunk re-emitted this frame, and the vertices copied to make them.
    ///
    /// The instrument R23 was missing. A chunk-cache hit is not a free frame: `CachedChunk::append`
    /// copies the chunk's vertices into the live buffers, applying the translation as it goes, and
    /// `replay_cached_chunk` rebuilds every op with rebased ranges. So a scrolling frame that hits
    /// the cache every frame still costs CPU proportional to what the chunk holds — and until this
    /// pair there was no number for "what a replay re-emits", only `chunk_cache_hits`, which counts
    /// the frames that pay it rather than the work they pay.
    ///
    /// Read against `scene_ops` and `rect_vertices`: those count what the frame ended with, and
    /// these count how much of it arrived through a replay. A frame whose two are equal did no
    /// re-emission at all (everything was emitted fresh); a frame where `replayed_ops` equals
    /// `scene_ops` was entirely replayed.
    pub replay_ops: u32,
    pub replay_vertices: u32,
    /// Draws skipped because the op's own clip excludes all of its geometry.
    ///
    /// Reads beside `draws`: both are draws the op stream asked for, and only one of them was
    /// issued. A repainted chunk replays every op it holds under a `chunk ∩ damage` scissor, so
    /// the difference is what the repaint no longer pays for.
    pub culled: u32,
    /// Layers skipped whole because their box and their repaint clip did not meet.
    ///
    /// The unit II.5 asks for, counted: a chunk is the *selection* unit, but a layer inside a
    /// selected chunk whose composite cannot touch the clip costs a clear, a capture, a level
    /// chain and a composite for nothing.
    pub culled_layers: u32,
    /// Primitives the frame's draws submitted, in the unit the device processes.
    ///
    /// Counted at the draw rather than derived from the vertex buffers afterwards, because the two
    /// are not the same number and the gap is the whole reason this exists: a batch is one shared
    /// unit quad drawn N times, so the vertex buffer holds six vertices and the wire carries 2 048
    /// primitives. `frame.triangles` used to be a sum of the three vertex counters over three, which
    /// told a frame of a thousand boxes it had submitted 2 — an arithmetic answer to a question about
    /// a different frame.
    pub triangles: u32,
    /// Materials compiled this frame: cache misses on the composition, each a WGSL build.
    pub compositions: u32,
    /// Time spent building those modules, in nanoseconds.
    pub compose_ns: u64,
    /// Effect draws issued.
    pub materials: u32,
    /// Layer or backdrop targets rebuilt because their size or depth changed.
    pub target_rebuilds: u32,
    /// Time spent in `start_pass`, in nanoseconds.
    pub start_pass_ns: u64,
    /// Time spent copying snapshots, in nanoseconds.
    pub copy_ns: u64,
    /// Time spent in effect draws, in nanoseconds.
    pub materials_ns: u64,
    /// Time spent ensuring layer targets exist, in nanoseconds.
    pub targets_ns: u64,
    /// Time spent building backdrop pyramids, in nanoseconds.
    pub pyramid_ns: u64,
    /// Time spent ending the encoder, in nanoseconds.
    pub finish_ns: u64,
    /// Time spent flushing uniforms, in nanoseconds.
    pub flush_ns: u64,
    /// Time spent in `queue.submit`, in nanoseconds.
    pub submit_ns: u64,
    /// Time spent beginning a layer's own pass, in nanoseconds.
    pub layer_open_ns: u64,
    /// Time spent beginning the pass that composites an ended layer onto its parent.
    pub composite_ns: u64,
    /// Time spent in the passes a split phase renders its groups through.
    pub chain_pass_ns: u64,
    /// Bind groups built for effect draws: the cache misses, not the draws.
    pub bind_groups: u32,
    /// Effect group acquisitions that came from the view cache: the hits beside the misses above.
    ///
    /// Read as a ratio against `bind_groups`. A frame whose hits are zero is not caching anything,
    /// and the reason is structural rather than a bug: the key names the source and target
    /// *views*, and a per-node offscreen layer owns a view of its own, so two boxes drawn through
    /// two layers cannot share a group however identical they are.
    pub bind_group_hits: u32,
    /// Time spent obtaining them, hit or built, in nanoseconds.
    pub bind_groups_ns: u64,
    /// Time spent preparing an effect draw, before its data is uploaded: composing the chain's
    /// WGSL for this group and looking the pipeline up.
    pub effect_setup_ns: u64,
    /// Time spent uploading an effect draw's quad and uniform block.
    ///
    /// Together with `effect_setup_ns` and `effect_issue_ns` this partitions `materials_ns`, which
    /// is what the first reading of the density ladder was missing: it could say an effect draw cost
    /// 55 µs and not which half of it to attack.
    pub effect_upload_ns: u64,
    /// Time spent issuing an effect draw: pipeline, vertex buffer, the ortho group and the draw.
    ///
    /// Contains `bind_groups_ns`, which is nested inside it rather than beside it — acquiring the
    /// texture group is part of issuing the draw. So
    /// `effect_setup_ns + effect_upload_ns + effect_issue_ns == materials_ns`, and the bind time is
    /// a sub-span of the third.
    pub effect_issue_ns: u64,
}

impl EncodeCensus {
    /// Sums `other` into `self`, for the workload that averages over frames.
    pub fn merge(&mut self, other: &Self) {
        self.passes += other.passes;
        self.pyramid_passes += other.pyramid_passes;
        self.layer_passes += other.layer_passes;
        self.composite_passes += other.composite_passes;
        self.copies += other.copies;
        self.capture_joins += other.capture_joins;
        self.draws += other.draws;
        self.triangles += other.triangles;
        self.merged += other.merged;
        self.texture_blocked += other.texture_blocked;
        self.instance_blocked += other.instance_blocked;
        self.replay_ops += other.replay_ops;
        self.replay_vertices += other.replay_vertices;
        self.culled += other.culled;
        self.culled_layers += other.culled_layers;
        self.compositions += other.compositions;
        self.compose_ns += other.compose_ns;
        self.materials += other.materials;
        self.target_rebuilds += other.target_rebuilds;
        self.start_pass_ns += other.start_pass_ns;
        self.copy_ns += other.copy_ns;
        self.materials_ns += other.materials_ns;
        self.targets_ns += other.targets_ns;
        self.pyramid_ns += other.pyramid_ns;
        self.finish_ns += other.finish_ns;
        self.flush_ns += other.flush_ns;
        self.submit_ns += other.submit_ns;
        self.layer_open_ns += other.layer_open_ns;
        self.composite_ns += other.composite_ns;
        self.chain_pass_ns += other.chain_pass_ns;
        self.bind_groups += other.bind_groups;
        self.bind_group_hits += other.bind_group_hits;
        self.bind_groups_ns += other.bind_groups_ns;
        self.effect_setup_ns += other.effect_setup_ns;
        self.effect_upload_ns += other.effect_upload_ns;
        self.effect_issue_ns += other.effect_issue_ns;
    }
}

static ENABLED: AtomicBool = AtomicBool::new(false);

/// Turns collection on. Diagnostic: off means the counters below are a load and a branch.
pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

#[inline(always)]
pub(crate) fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

thread_local! {
    static CENSUS: Cell<EncodeCensus> = const { Cell::new(EncodeCensus {
        passes: 0,
        pyramid_passes: 0,
        layer_passes: 0,
        composite_passes: 0,
        copies: 0,
        capture_joins: 0,
        draws: 0,
        triangles: 0,
        merged: 0,
        texture_blocked: 0,
        instance_blocked: 0,
        replay_ops: 0,
        replay_vertices: 0,
        culled: 0,
        culled_layers: 0,
        compositions: 0,
        compose_ns: 0,
        materials: 0,
        target_rebuilds: 0,
        start_pass_ns: 0,
        copy_ns: 0,
        materials_ns: 0,
        targets_ns: 0,
        pyramid_ns: 0,
        finish_ns: 0,
        flush_ns: 0,
        submit_ns: 0,
        layer_open_ns: 0,
        composite_ns: 0,
        chain_pass_ns: 0,
        bind_groups: 0,
        bind_group_hits: 0,
        bind_groups_ns: 0,
        effect_setup_ns: 0,
        effect_upload_ns: 0,
        effect_issue_ns: 0,
    }) };
}

/// Takes the frame's counts and clears them.
pub(crate) fn take() -> EncodeCensus {
    CENSUS.with(|cell| cell.replace(EncodeCensus::default()))
}

fn update(f: impl FnOnce(&mut EncodeCensus)) {
    CENSUS.with(|cell| {
        let mut census = cell.get();
        f(&mut census);
        cell.set(census);
    });
}

/// A render pass began for a layer's own content.
///
/// Counted in `passes` too: the total is the frame's cost and the split is which part of it.
pub(crate) fn layer_pass() {
    if enabled() {
        update(|census| {
            census.passes += 1;
            census.layer_passes += 1;
        });
    }
}

/// A render pass began to composite a finished layer onto its parent.
pub(crate) fn composite_pass() {
    if enabled() {
        update(|census| {
            census.passes += 1;
            census.composite_passes += 1;
        });
    }
}

/// A render pass began.
pub(crate) fn pass() {
    if enabled() {
        update(|census| census.passes += 1);
    }
}

/// A draw was issued, carrying `vertices` vertices across `instances` copies of them.
///
/// Both halves are needed and neither is derivable from the other: the count of draws says how many
/// commands the CPU issued, and this says how much geometry the device then processed. A draw of a
/// six-vertex quad across `n` instances is `2n` primitives and one draw, which is exactly the shape a
/// batch is — so a counter that could not see `instances` would report the batching as a regression.
pub(crate) fn drawn(vertices: u32, instances: u32) {
    if enabled() {
        update(|census| {
            census.draws += 1;
            census.triangles = census
                .triangles
                .saturating_add((vertices / 3).saturating_mul(instances));
        });
    }
}

#[path = "encode_census/counters.rs"]
mod counters;
pub(crate) use counters::*;
