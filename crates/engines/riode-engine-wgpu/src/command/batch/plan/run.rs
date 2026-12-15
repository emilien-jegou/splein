// Responsibility: One reorder run's emission, and the draws only a missing lane kept apart.

use super::*;
use rustc_hash::FxHashMap;

/// What one run contributed: draws merged, and draws only one missing lane kept apart.
#[derive(Clone, Copy, Default)]
pub(super) struct RunStats {
    pub(super) merged: usize,
    pub(super) texture_blocked: usize,
    pub(super) instance_blocked: usize,
}

impl RunStats {
    pub(super) fn absorb(&mut self, run: RunStats) {
        self.merged += run.merged;
        self.texture_blocked += run.texture_blocked;
        self.instance_blocked += run.instance_blocked;
    }
}

/// The placements an op already carries beyond its own box, which a planner run must extend rather
/// than overwrite: the emitter folds the ones it can see while the stream is still being written.
fn copied_placements(op: &Op) -> Vec<Placement> {
    match op {
        Op::SurfaceDirect {
            instances: Some(rest),
            ..
        } => rest.to_vec(),
        _ => Vec::new(),
    }
}

/// Whether two ops are the same mergeable draw kind — the shape `try_merge` accepts.
fn same_kind(last: &Op, next: &Op) -> bool {
    matches!(
        (last, next),
        (Op::BaseQuads { .. }, Op::BaseQuads { .. })
            | (Op::Glyphs { .. }, Op::Glyphs { .. })
            | (Op::Path { .. }, Op::Path { .. })
            | (Op::Images { .. }, Op::Images { .. })
    )
}

/// Appends `next` to `last` when both are the same mergeable draw kind.
fn try_merge(last: &mut Op, next: &Op) -> bool {
    match (last, next) {
        (Op::BaseQuads { count, .. }, Op::BaseQuads { count: add, .. })
        | (Op::Glyphs { count, .. }, Op::Glyphs { count: add, .. })
        | (Op::Path { count, .. }, Op::Path { count: add, .. })
        | (Op::Images { count, .. }, Op::Images { count: add, .. }) => {
            *count += *add;
            true
        }
        _ => false,
    }
}

/// Emits one sorted run: merges what shares a key, and counts what only the texture kept apart.
pub(super) fn flush_run(
    run: &mut Vec<Item>,
    src: &Batch,
    out: &mut Output,
    new_ops: &mut Vec<Op>,
) -> RunStats {
    if run.is_empty() {
        return RunStats::default();
    }
    // Sort a permutation, not the items. An `Item` carries an `Op` — a hundred-odd bytes of rects,
    // a paint's five chains and an optional placement list — so a comparison sort moves megabytes
    // of it per frame to order two thousand of them, while the keys being ordered are sixteen
    // bytes. Measured on `material_density` at 2 048 boxes this loop was a quarter of the plan's
    // 1.6 ms; the entries it sorts are eight bytes.
    let mut order: Vec<u32> = (0..u32::try_from(run.len()).unwrap_or(u32::MAX)).collect();
    order.sort_by_key(|&index| {
        let item = &run[index as usize];
        (item.key, item.order)
    });
    let mut stats = RunStats::default();
    let mut last: Option<(u64, u64)> = None;
    // The instance batches being built, by the key that claims them: the op that took the first
    // box, and the placements it draws. A run's members are pairwise disjoint by construction, so
    // a second box of one programme is the same draw as the first and belongs in its list.
    let mut batched: FxHashMap<u64, (usize, Vec<Placement>)> = FxHashMap::default();
    for &rank in &order {
        let item = &run[rank as usize];
        // A box a rank earlier in this run already claimed: the same programme, disjoint from
        // what claimed it, so one draw carries both — and the executor needs the lane for that.
        if let Some((key, placement)) = item.instance {
            if let Some((_, placements)) = batched.get_mut(&key) {
                placements.push(placement);
                stats.instance_blocked += 1;
                continue;
            }
        }
        let copied = copy_op(&item.op, src, out);
        if let Some((key, _)) = item.instance {
            // The first member is the op itself: its own box is `region`/`content`, so only the
            // boxes that follow it are stored — and the emitter may already have put some there
            // (`batch/fold.rs`), in which case this run continues that list rather than replacing it.
            batched.insert(key, (new_ops.len(), copied_placements(&item.op)));
        }
        if let Some((last_key, last_key_without_texture)) = last {
            if last_key == item.key
                && new_ops
                    .last_mut()
                    .is_some_and(|last| try_merge(last, &copied))
            {
                stats.merged += 1;
                continue;
            }
            // The counterfactual: the textureless keys agree and the kinds agree, so the texture
            // is the only thing keeping these two apart. Nothing merges here; the number is what
            // a bindless lane would save.
            if last_key_without_texture == item.key_without_texture
                && new_ops.last().is_some_and(|last| same_kind(last, &copied))
            {
                stats.texture_blocked += 1;
            }
        }
        last = Some((item.key, item.key_without_texture));
        new_ops.push(copied);
    }
    run.clear();
    // The lists land on the ops they belong to, one allocation each and only for an op that
    // actually grouped: an op with one placement keeps `None`, which is the whole ordinary path.
    for (_, (at, mut placements)) in batched {
        if placements.is_empty() {
            continue;
        }
        if let Some(Op::SurfaceDirect {
            instances, scissor, ..
        }) = new_ops.get_mut(at)
        {
            // The op's own scissor was its own box or nothing, which is what `instance_lane`
            // requires — a no-op clip for one box and a clip on every other member's for the
            // rest. The batch draws unclipped, and the run proof is what makes that equivalent.
            *scissor = None;
            placements.shrink_to_fit();
            *instances = Some(placements.into());
        }
    }
    stats
}
