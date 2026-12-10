// Responsibility: One reorder run's emission, and the draws only a missing lane kept apart.

use super::*;
use rustc_hash::FxHashSet;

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
    run.sort_by_key(|item| (item.key, item.order));
    let mut stats = RunStats::default();
    let mut last: Option<(u64, u64)> = None;
    // Instance keys already seen in this run: a run's members are pairwise disjoint by
    // construction, so a repeat is one draw an instance lane would have issued.
    let mut instanced: FxHashSet<u64> = FxHashSet::default();
    for item in run.drain(..) {
        let copied = copy_op(&item.op, src, out);
        note_instance(&mut instanced, &item, &mut stats);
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
    stats
}

/// Counts a surface a rank earlier in the run already claimed: one draw an instance lane would issue.
fn note_instance(seen: &mut FxHashSet<u64>, item: &Item, stats: &mut RunStats) {
    if let Some(key) = item.instance {
        if !seen.insert(key) {
            stats.instance_blocked += 1;
        }
    }
}
