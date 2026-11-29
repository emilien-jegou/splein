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
///
/// `groups` is per phase -- surface, overlay, composite -- because that is the number §3's pass
/// lists make a claim about: a port that should fuse into one draw and instead splits into two
/// has a boundary nothing asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Census {
    pub(crate) nodes: usize,
    pub(crate) passes: u32,
    pub(crate) bytes: u64,
    pub(crate) groups: [u16; 3],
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
    /// One ping-pong pair per depth: index 0 is the surface chain's own, index `k` belongs to a
    /// chain inside `k` open layers. Keyed by the same number the engine sizes its pools with
    /// (`layers.stack.len()`), because one shared pair cannot describe an inner chain writing the
    /// halves its outer chain is still reading.
    scratch: Vec<[ResourceId; 2]>,
    /// The target each open layer draws into, by nesting depth. A chain writes the innermost.
    layers: Vec<ResourceId>,
}

impl FramePlan {
    /// A plan for a `width x height` target, declaring the resources every frame has.
    pub(crate) fn new(width: u32, height: u32) -> Self {
        let mut plan = Self {
            resources: Vec::new(),
            nodes: Vec::new(),
            writes: Vec::new(),
            surface: ResourceId(0),
            scratch: Vec::new(),
            layers: Vec::new(),
        };
        let spec = |role| ResourceSpec {
            role,
            width: width.max(1),
            height: height.max(1),
            format: Format::Rgba16Float,
            mips: 0,
        };
        plan.surface = plan.declare(spec(Role::Target));
        plan.scratch_pair(0);
        plan
    }

    /// Declares a resource the frame needs and returns its identity.
    pub(crate) fn declare(&mut self, spec: ResourceSpec) -> ResourceId {
        let id = ResourceId(u16::try_from(self.resources.len()).unwrap_or(u16::MAX - 1));
        self.resources.push(spec);
        self.writes.push(0);
        id
    }

    /// Declares the target an open layer draws into, at `depth`.
    ///
    /// Indexed by the engine's own depth rather than by a counter here, and truncating first: a
    /// layer the engine skipped (a retained hit) or an end the recorder never sees cannot leave
    /// the plan claiming a target that is not open.
    pub(crate) fn record_layer(&mut self, depth: usize, spec: ResourceSpec) {
        self.layers.truncate(depth);
        let id = self.declare(spec);
        self.layers.push(id);
    }

    /// Forgets every layer target at or below `depth`, after the engine popped them.
    pub(crate) fn record_layer_end(&mut self, depth: usize) {
        self.layers.truncate(depth);
    }

    /// Records a layer's capture: the snapshot copy, then one Gaussian level per level built.
    ///
    /// The copy reads the *parent's* target, which is why it is recorded before the layer's own
    /// target is declared: a capture is what the layer is about to cover, not what it covers.
    pub(crate) fn record_capture(&mut self, spec: ResourceSpec, levels: u16, region: ResolvedRect) {
        let capture = self.declare(spec);
        let parent = self.innermost();
        let copy = self.write(capture, region);
        self.nodes.push(Node {
            kind: NodeKind::Copy,
            reads: vec![Read {
                resource: parent,
                version: self.current(parent),
                region: Some(region),
                lod: None,
            }],
            writes: vec![copy],
            region,
            passes: 0,
        });
        let mut level_region = region;
        for level in 1..=levels {
            level_region = halve(level_region);
            let source = self.current(capture);
            let write = self.write(capture, level_region);
            self.nodes.push(Node {
                kind: NodeKind::Downsample { level },
                reads: vec![Read {
                    resource: capture,
                    version: source,
                    region: Some(level_region),
                    lod: None,
                }],
                writes: vec![write],
                region: level_region,
                passes: 0,
            });
        }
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
        // A split chain renders through the pair *at its own depth*; a fused one touches no
        // scratch half, so it declares none.
        let depth = self.layers.len();
        let target = match record.target {
            Target::Surface => self.innermost(),
            Target::Scratch { parity } => self.scratch_pair(depth)[usize::from(parity % 2)],
        };
        let mut reads = Vec::new();
        if record.group > 0 {
            let previous = self.scratch_pair(depth)[usize::from((record.group - 1) % 2)];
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
        let mut groups = [0u16; 3];
        for node in &self.nodes {
            if let NodeKind::Raster { phase, .. } = node.kind {
                groups[phase_index(phase)] = groups[phase_index(phase)].saturating_add(1);
            }
        }
        Census {
            groups,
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

    /// The ping-pong pair a chain at `depth` renders through, declared on first use.
    ///
    /// Sized like the target that chain draws into, so a chain inside a half-sized layer halves
    /// its halves with it — the engine sizes `ensure_scratch(depth, target)` the same way.
    fn scratch_pair(&mut self, depth: usize) -> [ResourceId; 2] {
        while self.scratch.len() <= depth {
            let level = self.scratch.len();
            let exemplar = *self.spec(self.chain_target(level));
            let spec = ResourceSpec {
                role: Role::Scratch,
                ..exemplar
            };
            let halves = [self.declare(spec), self.declare(spec)];
            self.scratch.push(halves);
        }
        self.scratch[depth]
    }

    /// The target a chain at `level` draws into: the surface, or the layer open at that depth.
    ///
    /// Distinct from `innermost`, which is the target of the chain being recorded *now*: a pair
    /// declared for a depth the recorder walked past is still sized by that depth's own target.
    fn chain_target(&self, level: usize) -> ResourceId {
        if level == 0 {
            self.surface
        } else {
            self.layers[level - 1]
        }
    }

    /// The target a draw at this depth writes: the innermost open layer, or the surface.
    fn innermost(&self) -> ResourceId {
        self.layers.last().copied().unwrap_or(self.surface)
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

/// The next level of a capture: each axis halves, floored at one texel.
fn halve(region: ResolvedRect) -> ResolvedRect {
    ResolvedRect::new(
        region.x * 0.5,
        region.y * 0.5,
        (region.width * 0.5).max(1.0),
        (region.height * 0.5).max(1.0),
    )
}

/// The census' index for a phase: the same order `GroupPhase` declares.
fn phase_index(phase: GroupPhase) -> usize {
    match phase {
        GroupPhase::Surface => 0,
        GroupPhase::Overlay => 1,
        GroupPhase::Composite => 2,
    }
}
