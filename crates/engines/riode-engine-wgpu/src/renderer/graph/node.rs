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
