// Responsibility: Recording one frame as a plan: the resources it needs and the nodes it runs.

use super::*;

/// Which texture a group writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// The phase's real target: the surface, or the open layer's content.
    Surface,
    /// One half of a split chain's ping-pong pair.
    Scratch { parity: u8 },
}

/// What one fusion group contributes to the plan.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GroupRecord<'a> {
    pub(crate) phase: GroupPhase,
    pub(crate) group: u16,
    pub(crate) passes: u16,
    pub(crate) region: &'a ResolvedRect,
    pub(crate) target: Target,
}

/// One chain of fusion groups, as the runner is about to draw it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ChainRecord<'a> {
    pub(crate) phase: GroupPhase,
    /// Pass count per group, from `riode_primitives::group_pass_counts`.
    pub(crate) passes: &'a [u32],
    pub(crate) region: &'a ResolvedRect,
}

/// Counts a planner and a probe both need: nodes are draws, passes are what the ports authored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Census {
    pub(crate) nodes: usize,
    pub(crate) passes: u32,
    pub(crate) bytes: u64,
}

/// One frame's execution plan.
///
/// This is the representation the executor, the ledger and the damage plan should all be reading:
/// a node names the versions it consumes and produces, so "what does this draw depend on" and
/// "what may share this memory" are lookups rather than reconstructions.
pub(crate) struct FramePlan {
    resources: Vec<ResourceSpec>,
    nodes: Vec<Node>,
    /// Writes so far per resource: the version a read sees is `writes - 1`.
    writes: Vec<u16>,
    surface: ResourceId,
    scratch: [ResourceId; 2],
}

impl FramePlan {
    /// A plan for a `width x height` target, declaring the resources every frame has.
    pub(crate) fn new(width: u32, height: u32) -> Self {
        let mut plan = Self {
            resources: Vec::new(),
            nodes: Vec::new(),
            writes: Vec::new(),
            surface: ResourceId(0),
            scratch: [ResourceId(1), ResourceId(2)],
        };
        let spec = |role| ResourceSpec {
            role,
            width: width.max(1),
            height: height.max(1),
            format: Format::Rgba16Float,
            mips: 0,
        };
        plan.surface = plan.declare(spec(Role::Target));
        plan.declare(spec(Role::Scratch));
        plan.declare(spec(Role::Scratch));
        plan
    }

    /// Declares a resource the frame needs and returns its identity.
    pub(crate) fn declare(&mut self, spec: ResourceSpec) -> ResourceId {
        let id = ResourceId(self.resources.len() as u8);
        self.resources.push(spec);
        self.writes.push(0);
        id
    }

    /// Records one phase's chain: one node per fusion group, the last one landing on the target.
    pub(crate) fn record_chain(&mut self, record: ChainRecord<'_>) {
        let last = record.passes.len().saturating_sub(1);
        for (group, passes) in record.passes.iter().enumerate() {
            let target = if group == last {
                Target::Surface
            } else {
                Target::Scratch {
                    parity: (group % 2) as u8,
                }
            };
            self.record_group(GroupRecord {
                phase: record.phase,
                group: group as u16,
                passes: u16::try_from(*passes).unwrap_or(u16::MAX),
                region: record.region,
                target,
            });
        }
    }

    /// Records one fusion group.
    ///
    /// A group past the first of a split chain reads the half its predecessor wrote, and the last
    /// group writes the phase's real target — which is what the runner does, recorded rather than
    /// reconstructed, so the plan cannot disagree with the frame it describes.
    pub(crate) fn record_group(&mut self, record: GroupRecord<'_>) {
        let target = match record.target {
            Target::Surface => self.surface,
            Target::Scratch { parity } => self.scratch[usize::from(parity % 2)],
        };
        let mut reads = Vec::new();
        if record.group > 0 {
            let previous = self.scratch[usize::from((record.group - 1) % 2)];
            reads.push(Read {
                resource: previous,
                version: self.current(previous),
                region: Some(*record.region),
                lod: None,
            });
        }
        let write = self.write(target, *record.region);
        self.nodes.push(Node {
            kind: NodeKind::Raster {
                phase: record.phase,
                group: record.group,
            },
            reads,
            writes: vec![write],
            region: *record.region,
            passes: record.passes,
        });
    }

    /// The nodes, in execution order.
    pub(crate) fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// The spec a resource was declared with.
    pub(crate) fn spec(&self, id: ResourceId) -> &ResourceSpec {
        &self.resources[usize::from(id.0)]
    }

    /// Everything a trace line reports about this plan.
    pub(crate) fn census(&self) -> Census {
        Census {
            nodes: self.nodes.len(),
            passes: self.nodes.iter().map(|node| u32::from(node.passes)).sum(),
            bytes: self
                .resources
                .iter()
                .filter(|spec| spec.role != Role::Target)
                .map(ResourceSpec::bytes)
                .sum(),
        }
    }

    /// The version a read of `id` sees right now.
    fn current(&self, id: ResourceId) -> Version {
        Version(self.writes[usize::from(id.0)].saturating_sub(1))
    }

    /// Produces the next version of `id`, over `region`.
    fn write(&mut self, id: ResourceId, region: ResolvedRect) -> Write {
        let slot = usize::from(id.0);
        let version = Version(self.writes[slot]);
        self.writes[slot] += 1;
        Write {
            resource: id,
            version,
            region: Some(region),
        }
    }
}
