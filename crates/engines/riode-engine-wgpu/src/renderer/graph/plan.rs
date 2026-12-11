// Responsibility: Recording one frame as a plan: the resources it needs and the nodes it runs.

use super::*;
use super::super::super::compose::Fusion;

/// What one fusion group contributes to the plan.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GroupRecord<'a> {
    pub(crate) phase: GroupPhase,
    pub(crate) group: u16,
    pub(crate) passes: u16,
    pub(crate) region: &'a ResolvedRect,
    pub(crate) target: Target,
    /// What this group reads from a capture, when its phase samples one.
    pub(crate) backdrop: Option<BackdropRead>,
}

/// One chain of fusion groups, as the runner is about to draw it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ChainRecord<'a> {
    pub(crate) phase: GroupPhase,
    /// Pass count per group, from `super::super::super::compose::group_pass_counts`.
    pub(crate) passes: &'a [u32],
    pub(crate) region: &'a ResolvedRect,
    pub(crate) backdrop: Option<BackdropRead>,
}

/// One frame's execution plan.
///
/// This is the representation the executor, the ledger and the damage plan should all be reading:
/// a node names the versions it consumes and produces, so "what does this draw depend on" and
/// "what may share this memory" are lookups rather than reconstructions.
pub(crate) struct FramePlan {
    resources: Vec<ResourceSpec>,
    pub(super) nodes: Vec<Node>,
    /// Writes so far per resource: the version a read sees is `writes - 1`.
    writes: Vec<u16>,
    surface: ResourceId,
    /// One ping-pong pair per depth: index 0 is the surface chain's own, index `k` belongs to a
    /// chain inside `k` open layers. Keyed by the same number the engine sizes its pools with
    /// (`layers.stack.len()`), because one shared pair cannot describe an inner chain writing the
    /// halves its outer chain is still reading.
    scratch: Vec<[ResourceId; 2]>,
    /// The target each open layer draws into, by nesting depth. A chain writes the innermost.
    pub(super) layers: Vec<ResourceId>,
    /// The capture each open layer samples, by the same depth. `None` for a layer that reads no
    /// backdrop, which is most of them: the slot exists so a layer that does read one cannot be
    /// confused with its parent's.
    pub(super) captures: Vec<Option<ResourceId>>,
    /// Whether the nodes are recorded. The schedule is decided either way — a plan that only
    /// exists when a probe asks for it can describe a frame but cannot drive one — while the
    /// per-node detail is the part worth paying for only under the trace.
    recording: bool,
    /// The fusion partition the plan schedules: it decides how many groups a phase's pass list
    /// splits into, so it must be the renderer's arm and not a default.
    fusion: Fusion,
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
            captures: Vec::new(),
            recording: false,
            fusion: Fusion::Fused,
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

    /// Turns node recording on or off for this frame.
    pub(crate) fn set_recording(&mut self, recording: bool) {
        self.recording = recording;
    }

    /// The fusion partition this frame schedules.
    pub(crate) fn set_fusion(&mut self, fusion: Fusion) {
        self.fusion = fusion;
    }

    /// Plans one phase's chain and returns the schedule the executor follows.
    ///
    /// The plan makes the decision: how many groups the phase's pass list splits into, and which
    /// target each of them writes. The executor used to read those counts out of the paint itself
    /// and hand them over to be recorded, so the plan could only describe a decision already
    /// made — a trace, not a driver.
    pub(crate) fn plan_chain(
        &mut self,
        phase: GroupPhase,
        paint: &LayerPaint,
        region: ResolvedRect,
        backdrop: Option<BackdropRead>,
    ) -> ChainPlan {
        let groups = u16::try_from(super::super::super::compose::group_count(paint, phase, self.fusion))
            .unwrap_or(u16::MAX);
        if self.recording {
            let passes = super::super::super::compose::group_pass_counts(paint, phase, self.fusion);
            self.record_chain(ChainRecord {
                phase,
                passes: &passes,
                region: &region,
                backdrop,
            });
        }
        ChainPlan::new(groups)
    }


    /// Declares a resource the frame needs and returns its identity.
    pub(crate) fn declare(&mut self, spec: ResourceSpec) -> ResourceId {
        let id = ResourceId(u16::try_from(self.resources.len()).unwrap_or(u16::MAX - 1));
        self.resources.push(spec);
        self.writes.push(0);
        id
    }

    /// Records one phase's chain: one node per fusion group, the last one landing on the target.
    fn record_chain(&mut self, record: ChainRecord<'_>) {
        let groups = u16::try_from(record.passes.len()).unwrap_or(u16::MAX);
        for (group, passes) in record.passes.iter().enumerate() {
            self.record_group(GroupRecord {
                phase: record.phase,
                group: counts::small(group),
                passes: u16::try_from(*passes).unwrap_or(u16::MAX),
                region: record.region,
                target: chain_target(counts::small(group), groups),
                backdrop: record.backdrop,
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
        // Every group of a backdrop-reading phase is recorded as reading the capture, not only the
        // ones whose passes happen to: a group is a subset of the phase's passes and any of them
        // may declare the dependency, so this errs towards keeping a level rather than dropping one.
        if record.backdrop.is_some() {
            if let Some(capture) = self.capture_in_scope(record.phase) {
                reads.push(Read {
                    resource: capture,
                    version: self.current(capture),
                    region: Some(*record.region),
                    lod: record.backdrop.map(|backdrop| backdrop.lod),
                });
            }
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

    /// The cse guard: pairs of recorded nodes that did the same work.
    ///
    /// Two nodes are duplicates when they evaluated the same passes over the same region from
    /// exactly the same reads, and wrote disjoint resources — the second therefore produced
    /// pixels the first already produced, and a scheduler that walks the plan could fold them.
    /// The value is the assertion, not a saving: sharing already converges identical work at
    /// runtime (`CaptureShare` skips the second card's copy, the pool keys on
    /// `(w, h, mips)`), so a non-empty report here means the sharing rule changed above the
    /// plan and the plan noticed. Same resource in both write sets is a re-write, not a
    /// duplicate, and never reports.
    pub(crate) fn cse_findings(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for (i, a) in self.nodes.iter().enumerate() {
            for (j, b) in self.nodes[i + 1..].iter().enumerate() {
                let j = i + 1 + j;
                if a.writes
                    .iter()
                    .any(|w| b.writes.iter().any(|other| other.resource == w.resource))
                {
                    continue;
                }
                if a.kind == b.kind
                    && a.passes == b.passes
                    && a.region == b.region
                    && a.reads == b.reads
                {
                    out.push((i, j));
                }
            }
        }
        out
    }

    /// The spec a resource was declared with.
    pub(crate) fn spec(&self, id: ResourceId) -> &ResourceSpec {
        &self.resources[usize::from(id.0)]
    }

    /// Every resource the plan declared, by identity, in declaration order.
    pub(crate) fn resources(&self) -> impl Iterator<Item = (ResourceId, &ResourceSpec)> + '_ {
        self.resources
            .iter()
            .enumerate()
            .map(|(slot, spec)| (ResourceId(counts::small(slot)), spec))
    }

    /// Everything a trace line reports about this plan.
    pub(crate) fn census(&self) -> Census {
        let mut groups = [0u16; 3];
        for node in &self.nodes {
            if let NodeKind::Raster { phase, .. } = node.kind {
                groups[phase_index(phase)] = groups[phase_index(phase)].saturating_add(1);
            }
        }
        let levels: Vec<LevelLive> = self.levels_live();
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
            levels_built: levels.iter().map(|live| live.built).sum(),
            levels_read: levels
                .iter()
                .map(|live| live.read.map_or(0, |level| level + 1))
                .sum(),
            peak_bytes: self.peak_live_bytes(),
            cse: self.cse_findings().len(),
            packed_bytes: self.packed_bytes(),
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
    pub(super) fn innermost(&self) -> ResourceId {
        self.layers.last().copied().unwrap_or(self.surface)
    }

    /// The version a read of `id` sees right now.
    pub(super) fn current(&self, id: ResourceId) -> Version {
        Version(self.writes[usize::from(id.0)].saturating_sub(1))
    }

    /// Produces the next version of `id`, over `region`.
    pub(super) fn write(&mut self, id: ResourceId, region: ResolvedRect) -> Write {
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

/// The census' index for a phase: the same order `GroupPhase` declares.
fn phase_index(phase: GroupPhase) -> usize {
    match phase {
        GroupPhase::Surface => 0,
        GroupPhase::Overlay => 1,
        GroupPhase::Composite => 2,
    }
}
