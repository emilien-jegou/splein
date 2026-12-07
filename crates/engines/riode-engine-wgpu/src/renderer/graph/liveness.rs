// Responsibility: What the plan's reads demand of its memory: level liveness, and how much must be resident at once.

use super::*;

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
    /// Levels of every capture chain the frame built, and how many of them a read reaches. The
    /// gap is what a dead-level pass would stop paying for: a chain built to a radius this frame
    /// never samples cost a pass per unread level, and nothing on screen said so.
    pub(crate) levels_built: u32,
    pub(crate) levels_read: u32,
    /// The most transient memory the frame has to have resident at once, against `bytes` above,
    /// which is the sum of what it allocated. The difference is what an aliasing allocator could
    /// give back — a number to price the work with, not one the frame is spending yet.
    pub(crate) peak_bytes: u64,
    /// How many pairs of recorded nodes did identical work (`FramePlan::cse_findings`). The
    /// runtime sharing rules are supposed to converge identical work before it is recorded, so
    /// the healthy reading is zero: a pair here is the guard firing, not a saving taken.
    pub(crate) cse: usize,
    /// The transient total once non-overlapping allocations of one size class share a texture
    /// (`FramePlan::packed_bytes`). Against `bytes` above: the alias half of the ledger, the
    /// number an allocator that packs would have to beat, not one the frame is spending yet.
    pub(crate) packed_bytes: u64,
}

/// How much of one capture's level chain the frame reads.
///
/// Level `k` of a capture is one `Downsample` pass, so a level nobody samples is a pass the frame
/// pays for and does not need. `None` for `read` is the louder finding: a snapshot that no node
/// samples at all was copied for nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LevelLive {
    /// Level 0 plus every downsampled level: the length of the chain the frame builds.
    pub(crate) built: u32,
    /// The deepest level any node names, `None` when nothing samples the capture at all.
    pub(crate) read: Option<u32>,
}

impl FramePlan {
    /// Every capture's chain, in declaration order, with what the plan's reads demand of it.
    ///
    /// The question a dead-level pass asks, answered from the reads rather than from the radius
    /// the chain was sized with: a read states the level it lands on (`blur_lod`), so a level is
    /// live exactly when some raster node names it. A downsample's own read of the level below is
    /// not demand — it is how the level above gets built — which is why only sampled reads count.
    pub(crate) fn levels_live(&self) -> Vec<LevelLive> {
        let mut live: Vec<LevelLive> = Vec::new();
        let mut index_of: Vec<Option<usize>> = Vec::new();
        for (id, spec) in self.resources() {
            index_of.push(None);
            if spec.role != Role::Capture {
                continue;
            }
            index_of[usize::from(id.0)] = Some(live.len());
            live.push(LevelLive {
                built: spec.mips + 1,
                read: None,
            });
        }
        for node in self.nodes() {
            for read in &node.reads {
                let Some(lod) = read.lod else { continue };
                let Some(&Some(at)) = index_of.get(usize::from(read.resource.0)) else {
                    continue;
                };
                let chain = &mut live[at];
                // A read past the deepest level clamps to it: the chain is as deep as the
                // allocation made it, and the sampler's own clamp is what a read past the end
                // gets on the device too.
                let level = texel::offset(lod, Rounding::Ceil).min(chain.built.saturating_sub(1));
                chain.read = Some(chain.read.map_or(level, |was| was.max(level)));
            }
        }
        live
    }
}

impl FramePlan {
    /// The most transient memory the frame must have resident at once.
    ///
    /// Every version of a resource lives from the node that writes it to the last node that reads
    /// it; the peak of those overlaps is the smallest an arena that reuses one allocation could
    /// have been, so `Census::bytes - peak_live_bytes` is what an aliasing allocator gives back.
    /// Frames' targets are left out, exactly as `bytes` leaves them out: the surface and a layer's
    /// content are what the frame draws, not what it borrows.
    ///
    /// This is the ledger's other half and it is deliberately only a measurement. Sharing a
    /// texture between two versions that never overlap needs the size-class table the pooled
    /// captures use, so it is a step after that table, not a promise made here.
    pub(crate) fn peak_live_bytes(&self) -> u64 {
        // One span per *allocation*, not per version: a capture's levels are one texture, so a
        // version's footprint is not the whole chain and summing versions would count it twice.
        // What an aliasing allocator reuses is the allocation, so the span is the first node that
        // touches a resource to the last one that does.
        let mut spans: Vec<(ResourceId, usize, usize)> = Vec::new();
        let mut touch = |resource: ResourceId, at: usize| match spans.iter_mut().find(|s| s.0 == resource) {
            Some(span) => span.2 = span.2.max(at),
            None => spans.push((resource, at, at)),
        };
        for (at, node) in self.nodes().iter().enumerate() {
            for write in &node.writes {
                touch(write.resource, at);
            }
            for read in &node.reads {
                touch(read.resource, at);
            }
        }
        let transient = |resource: ResourceId| {
            let spec = self.spec(resource);
            (spec.role != Role::Target).then(|| spec.bytes())
        };
        (0..self.nodes().len())
            .map(|at| {
                spans
                    .iter()
                    .filter(|span| span.1 <= at && at <= span.2)
                    .filter_map(|span| transient(span.0))
                    .sum()
            })
            .max()
            .unwrap_or(0)
    }
}
