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
    /// Time spent obtaining them, hit or built, in nanoseconds.
    pub bind_groups_ns: u64,
}

impl EncodeCensus {
    /// Sums `other` into `self`, for the workload that averages over frames.
    pub fn merge(&mut self, other: &Self) {
        self.passes += other.passes;
        self.pyramid_passes += other.pyramid_passes;
        self.layer_passes += other.layer_passes;
        self.composite_passes += other.composite_passes;
        self.copies += other.copies;
        self.draws += other.draws;
        self.merged += other.merged;
        self.texture_blocked += other.texture_blocked;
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
        self.bind_groups_ns += other.bind_groups_ns;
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
        draws: 0,
        merged: 0,
        texture_blocked: 0,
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
        bind_groups_ns: 0,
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

/// A draw call was issued.
pub(crate) fn draw() {
    if enabled() {
        update(|census| census.draws += 1);
    }
}

/// A draw was skipped because the op's own clip excludes all of its geometry.
pub(crate) fn culled() {
    if enabled() {
        update(|census| census.culled += 1);
    }
}

/// A material module was compiled, which is where a new paint shape stalls a frame.
pub(crate) fn composition(elapsed: std::time::Duration) {
    update(|census| {
        census.compositions += 1;
        census.compose_ns += elapsed.as_nanos().min(u64::MAX as u128) as u64;
    });
}

/// The plan merged `count` draws into others.
pub(crate) fn merged(count: usize) {
    if enabled() {
        update(|census| census.merged += count as u32);
    }
}

/// A whole layer was skipped: its box misses the clip it would have painted under.
pub(crate) fn culled_layer() {
    if enabled() {
        update(|census| census.culled_layers += 1);
    }
}

/// The plan found `count` draws the texture alone kept apart.
pub(crate) fn texture_blocked(count: usize) {
    if enabled() {
        update(|census| census.texture_blocked += count as u32);
    }
}

/// A backdrop pyramid level was built: a pass of its own, one per level.
pub(crate) fn pyramid_pass() {
    if enabled() {
        update(|census| {
            census.passes += 1;
            census.pyramid_passes += 1;
        });
    }
}

/// A layer snapshot was copied out of its parent target.
pub(crate) fn copy() {
    if enabled() {
        update(|census| census.copies += 1);
    }
}

/// A layer or backdrop target was recreated rather than reused.
pub(crate) fn target_rebuild() {
    if enabled() {
        update(|census| census.target_rebuilds += 1);
    }
}

/// Starts a timer for one of the three measured regions. `None` when collection is off.
#[inline(always)]
pub(crate) fn timer() -> Option<Instant> {
    enabled().then(Instant::now)
}

/// Records elapsed time into one of the measured regions.
#[inline(always)]
pub(crate) fn record(start: Option<Instant>, sink: fn(&mut EncodeCensus) -> &mut u64) {
    let Some(start) = start else {
        return;
    };
    let ns = start.elapsed().as_nanos().min(u64::MAX as u128) as u64;
    CENSUS.with(|cell| {
        let mut census = cell.get();
        *sink(&mut census) += ns;
        cell.set(census);
    });
}

/// An effect draw's bind group was built rather than taken from the view cache.
pub(crate) fn bind_group_built(built: bool) {
    if built && enabled() {
        update(|census| census.bind_groups += 1);
    }
}

/// An effect draw was issued.
pub(crate) fn material() {
    if enabled() {
        update(|census| census.materials += 1);
    }
}

pub(crate) fn start_pass_sink(census: &mut EncodeCensus) -> &mut u64 {
    &mut census.start_pass_ns
}

pub(crate) fn copy_sink(census: &mut EncodeCensus) -> &mut u64 {
    &mut census.copy_ns
}

pub(crate) fn material_sink(census: &mut EncodeCensus) -> &mut u64 {
    &mut census.materials_ns
}

pub(crate) fn layer_open_sink(census: &mut EncodeCensus) -> &mut u64 {
    &mut census.layer_open_ns
}

pub(crate) fn composite_sink(census: &mut EncodeCensus) -> &mut u64 {
    &mut census.composite_ns
}

pub(crate) fn chain_pass_sink(census: &mut EncodeCensus) -> &mut u64 {
    &mut census.chain_pass_ns
}

pub(crate) fn bind_group_sink(census: &mut EncodeCensus) -> &mut u64 {
    &mut census.bind_groups_ns
}

pub(crate) fn targets_sink(census: &mut EncodeCensus) -> &mut u64 {
    &mut census.targets_ns
}

pub(crate) fn pyramid_sink(census: &mut EncodeCensus) -> &mut u64 {
    &mut census.pyramid_ns
}

pub(crate) fn finish_sink(census: &mut EncodeCensus) -> &mut u64 {
    &mut census.finish_ns
}

pub(crate) fn flush_sink(census: &mut EncodeCensus) -> &mut u64 {
    &mut census.flush_ns
}

pub(crate) fn submit_sink(census: &mut EncodeCensus) -> &mut u64 {
    &mut census.submit_ns
}
