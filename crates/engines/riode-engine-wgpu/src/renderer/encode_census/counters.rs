// Responsibility: The counter increments a frame raises, one call site each.

use super::*;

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
        census.compose_ns += counts::nanos(elapsed.as_nanos());
    });
}

/// The plan merged `count` draws into others.
pub(crate) fn merged(count: usize) {
    if enabled() {
        update(|census| census.merged += counts::fitted(count));
    }
}

/// A retained chunk re-emitted `ops` ops carrying `vertices` vertices into the live batch.
pub(crate) fn replay(ops: usize, vertices: usize) {
    if enabled() {
        update(|census| {
            census.replay_ops += counts::fitted(ops);
            census.replay_vertices += counts::fitted(vertices);
        });
    }
}

/// A whole layer was skipped: its box misses the clip it would have painted under.
pub(crate) fn culled_layer() {
    if enabled() {
        update(|census| census.culled_layers += 1);
    }
}

/// The plan found draws that a lane it does not have would have merged: the texture's, and the
/// instance record's.
///
/// One call for both, because they are one question asked of one frame — "what is the planner
/// leaving on the table, and which lane would take it" — and a frame that reports one without the
/// other reads as if the other cost nothing.
pub(crate) fn blocked(texture: usize, instance: usize) {
    if enabled() {
        update(|census| {
            census.texture_blocked += counts::fitted(texture);
            census.instance_blocked += counts::fitted(instance);
        });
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
    let ns = counts::nanos(start.elapsed().as_nanos());
    CENSUS.with(|cell| {
        let mut census = cell.get();
        *sink(&mut census) += ns;
        cell.set(census);
    });
}

/// An effect draw's bind group was obtained: built, or taken from the view cache.
///
/// Both outcomes are recorded, because the ratio is the question. A frame that builds every group
/// says the cache cannot help it — the key is the view pair and each layer owns a view — while a
/// frame that hits says the group was shared and the remaining cost is elsewhere.
pub(crate) fn bind_group_obtained(built: bool) {
    if enabled() {
        update(|census| {
            if built {
                census.bind_groups += 1;
            } else {
                census.bind_group_hits += 1;
            }
        });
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

pub(crate) fn effect_setup_sink(census: &mut EncodeCensus) -> &mut u64 {
    &mut census.effect_setup_ns
}

pub(crate) fn effect_upload_sink(census: &mut EncodeCensus) -> &mut u64 {
    &mut census.effect_upload_ns
}

pub(crate) fn effect_issue_sink(census: &mut EncodeCensus) -> &mut u64 {
    &mut census.effect_issue_ns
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

/// A backdrop read that joined a snapshot the frame already held and had not painted over.
pub(crate) fn capture_join() {
    if enabled() {
        update(|census| census.capture_joins += 1);
    }
}
