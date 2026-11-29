// Responsibility: How much of a capture's level chain the plan's reads actually demand.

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
                let level = (lod.max(0.0).ceil() as u32).min(chain.built.saturating_sub(1));
                chain.read = Some(chain.read.map_or(level, |was| was.max(level)));
            }
        }
        live
    }
}
