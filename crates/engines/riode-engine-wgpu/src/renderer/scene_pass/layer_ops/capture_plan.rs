// Responsibility: Proposes which of a frame's root backdrop readers one capture can serve.

use super::imports::*;
use super::ScenePassExecutor;

/// One copy and one level chain serving a run of root backdrop readers.
pub(crate) struct CaptureGroup {
    /// The union of every member's capture rect.
    pub(crate) rect: ResolvedRect,
    /// The chain depth every member asks for: the depth the group's snapshot is built at, and the
    /// reason its members read one texture. A card wanting a different depth cannot join.
    pub(crate) mips: u32,
    /// How many layers read it. A group of one has nothing to share and copies its own box.
    pub(crate) members: u32,
}

/// What the frame's ops say about sharing, decided before any of them runs.
///
/// A capture is a *copy of the frame target*, so its contents are truth two cards can share: a
/// later card may read the earlier copy exactly where nothing has painted over what it needs. The
/// plan is that rule applied to the op stream — it walks the frame, remembers the rects that write
/// the target, and joins a card to the open group when none of the writes since the group opened
/// reaches the card's own capture rect. The first member's copy is widened to the union, so the
/// members after it have nothing left to copy and no chain to build.
///
/// A proposal, not a promise: the executor asks the ledger at run time and falls back to a private
/// capture if the frame did something the plan did not model.
#[derive(Default)]
pub(crate) struct CapturePlan {
    groups: Vec<CaptureGroup>,
    member_of: Vec<Option<usize>>,
}

impl CapturePlan {
    /// The group an op index belongs to, if it reads the backdrop at the root.
    pub(crate) fn group(&self, index: usize) -> Option<&CaptureGroup> {
        self.member_of
            .get(index)
            .copied()
            .flatten()
            .and_then(|group| self.groups.get(group))
    }
}

/// A group under construction: where it opened, and what it covers.
struct Open {
    group: usize,
    /// How many writes the frame had made when the group opened.
    at: usize,
}

/// Groups the root backdrop readers of `ops`.
pub(crate) fn capture_plan(ops: &[Op], scale: f32, sw: u32, sh: u32) -> CapturePlan {
    let mut plan = CapturePlan {
        groups: Vec::new(),
        member_of: vec![None; ops.len()],
    };
    let surface = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(sw as f32)
        .height(sh as f32)
        .build();
    let mut writes: Vec<ResolvedRect> = Vec::new();
    let mut depth = 0usize;
    let mut open: Option<Open> = None;
    for (index, op) in ops.iter().enumerate() {
        match op {
            Op::BeginLayer {
                region,
                content,
                paint,
                ..
            } => {
                if depth == 0 && paint.reads_backdrop() {
                    let rect = ScenePassExecutor::backdrop_rect(paint, region, content, scale);
                    let mips = ScenePassExecutor::backdrop_mips(
                        sw,
                        sh,
                        ScenePassExecutor::backdrop_sigma(paint, content, scale),
                    );
                    let joins = open.as_ref().filter(|open| {
                        // The snapshot a card reads is a pooled texture matched on
                        // `(surface size, chain depth)`, so two cards only ever share one when
                        // they ask for the same depth — otherwise the second one reads a texture
                        // the first never wrote. The ledger checks the slot itself; declining
                        // here keeps the widened copy from being wasted on a card that cannot
                        // use it.
                        plan.groups[open.group].mips == mips
                            && !writes[open.at.min(writes.len())..]
                                .iter()
                                .any(|write| write.intersects(&rect))
                    });
                    match joins {
                        Some(open) => {
                            let entry = &mut plan.groups[open.group];
                            entry.rect = union(&entry.rect, &rect);
                            entry.members += 1;
                            plan.member_of[index] = Some(open.group);
                        }
                        None => {
                            plan.groups.push(CaptureGroup {
                                rect,
                                mips,
                                members: 1,
                            });
                            let group = plan.groups.len() - 1;
                            plan.member_of[index] = Some(group);
                            open = Some(Open {
                                group,
                                at: writes.len(),
                            });
                        }
                    }
                }
                depth += 1;
            }
            Op::EndLayer { region, .. } => {
                depth = depth.saturating_sub(1);
                // A composite at the root writes the frame target — the one write a later card
                // has to be measured against.
                if depth == 0 {
                    writes.push(*region);
                }
            }
            _ if depth == 0 => {
                // A draw outside any layer paints the same target the capture reads.
                writes.push(match op {
                    // A planned batch is several boxes in one op, and the capture has to cover
                    // every one of them: the op's own box is only the first.
                    Op::SurfaceDirect {
                        region, instances, ..
                    } => instances
                        .iter()
                        .flat_map(|list| list.iter())
                        .fold(*region, |acc, placement| union(&acc, &placement.region)),
                    Op::Chain { region, .. } => *region,
                    _ => surface,
                });
            }
            _ => {}
        }
    }
    plan
}

/// The bounding box of two rects.
fn union(a: &ResolvedRect, b: &ResolvedRect) -> ResolvedRect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    let right = (a.x + a.width).max(b.x + b.width);
    let bottom = (a.y + a.height).max(b.y + b.height);
    ResolvedRect::builder()
        .x(x)
        .y(y)
        .width(right - x)
        .height(bottom - y)
        .build()
}

#[cfg(test)]
#[path = "capture_plan_tests.rs"]
mod tests;
