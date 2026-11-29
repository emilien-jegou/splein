// Responsibility: One execution unit of a frame's plan: what it reads, what it writes, where.

use super::*;

/// What a node executes. One variant per physical unit, not per effect: an effect is a chain of
/// passes inside one `Raster` node, never a node kind of its own.
///
/// Only the kinds the recorder constructs are declared: an unused variant is a warning, and a
/// speculative one is worse than an absent one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NodeKind {
    /// One fusion group of one phase: one raster pass over the group's passes.
    Raster { phase: GroupPhase, group: u16 },
    /// The layer snapshot: the parent's pixels, copied into the capture.
    Copy,
    /// One level of a capture's Gaussian chain, built from the level below it.
    Downsample { level: u16 },
}

/// Which texture a group writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// The phase's real target: the surface, or the open layer's content.
    Surface,
    /// One half of a split chain's ping-pong pair.
    Scratch { parity: u8 },
}

/// The target group `group` of a `groups`-long chain writes.
///
/// The one statement of the rule: the last group lands on the phase's real target, and every group
/// before it ping-pongs through the pair at its depth. It lives here because it is a property of
/// the schedule the plan decides, not of the code that draws it.
pub(crate) fn chain_target(group: u16, groups: u16) -> Target {
    if group + 1 >= groups.max(1) {
        Target::Surface
    } else {
        Target::Scratch {
            parity: (group % 2) as u8,
        }
    }
}

/// The schedule the plan hands the executor for one phase's chain.
///
/// Groups are draws and the target each writes is the plan's decision, so the executor draws what
/// this says rather than making the same decision a second time — which is what keeps the recorded
/// plan and the frame from disagreeing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ChainPlan {
    groups: u16,
}

impl ChainPlan {
    /// A chain of `groups` fusion groups; a phase always has at least one.
    pub(crate) fn new(groups: u16) -> Self {
        Self {
            groups: groups.max(1),
        }
    }

    /// How many draws the phase splits into.
    pub(crate) fn groups(&self) -> u16 {
        self.groups
    }

    /// Each group and the target it writes, in the order the executor draws them.
    pub(crate) fn targets(&self) -> impl Iterator<Item = (u16, Target)> + '_ {
        (0..self.groups).map(|group| (group, chain_target(group, self.groups)))
    }
}

/// What a chain samples from a capture, when it samples one at all.
///
/// The level, not the resource: which capture is in scope is the plan's own bookkeeping, while the
/// level is the chain's own derivation — `blur_lod` in the shader, and the engine's one host-side
/// statement of it, from the same sigma. Without it a level's liveness cannot be expressed, because
/// nothing says how deep into the chain a pass reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BackdropRead {
    /// The capture level the chain's passes read, as `blur_lod` computes it: level `k` represents
    /// `CAPTURE_SIGMA * 2^(k-1)` capture texels, and level 0 is the sharp copy.
    pub(crate) lod: f32,
}

/// One read of one version of one resource.
///
/// `region` is the part of the write the node actually needs, which is what makes damage a
/// property of the plan rather than a notion bolted on beside it: a node's required input is the
/// union of its reads' regions, and its affected output is the inverse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Read {
    pub(crate) resource: ResourceId,
    pub(crate) version: Version,
    pub(crate) region: Option<ResolvedRect>,
    /// The Gaussian level a sample names, when the read is a filtered one.
    pub(crate) lod: Option<f32>,
}

/// One write, producing the next version of a resource.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Write {
    pub(crate) resource: ResourceId,
    pub(crate) version: Version,
    pub(crate) region: Option<ResolvedRect>,
}

/// One node of the plan.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Node {
    pub(crate) kind: NodeKind,
    pub(crate) reads: Vec<Read>,
    pub(crate) writes: Vec<Write>,
    /// The region the node covers, in device px.
    pub(crate) region: ResolvedRect,
    /// How many authored passes this node evaluates; zero for engine work (a snapshot copy, a
    /// level of the chain). A census needs the distinction: nodes are draws, passes are what a
    /// port wrote, and the whole point of the count is that they need not be equal.
    pub(crate) passes: u16,
}
