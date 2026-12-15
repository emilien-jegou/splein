// Responsibility: The plan's layer bookkeeping: which target is open at which depth, and its snapshot.

use super::*;

impl FramePlan {
    /// Declares the target an open layer draws into, at `depth`, and the capture it samples.
    ///
    /// Indexed by the engine's own depth rather than by a counter here, and truncating first: a
    /// layer the engine skipped (a retained hit) or an end the recorder never sees cannot leave
    /// the plan claiming a target that is not open. `capture` is the resource the layer's passes
    /// sample — declared by `record_capture` just before this, because a snapshot of the parent
    /// is what the layer is about to cover rather than what it covers.
    pub(crate) fn record_layer(
        &mut self,
        depth: usize,
        spec: ResourceSpec,
        capture: Option<ResourceId>,
    ) {
        self.layers.truncate(depth);
        self.captures.truncate(depth);
        let id = self.declare(spec);
        self.layers.push(id);
        self.captures.push(capture);
    }

    /// Forgets every layer target at or below `depth`, after the engine popped them.
    ///
    /// A capture deliberately outlives its layer by one composite: the chain that lands the layer
    /// runs after the pop and samples the snapshot the layer opened with, so the entry for the
    /// depth just closed is left in place until the next layer at that depth replaces it.
    pub(crate) fn record_layer_end(&mut self, depth: usize) {
        self.layers.truncate(depth);
    }

    /// Records a layer's capture: the snapshot copy, then one Gaussian level per level built.
    ///
    /// The copy reads the *parent's* target, which is why it is recorded before the layer's own
    /// target is declared: a capture is what the layer is about to cover, not what it covers.
    /// Returns the resource, which the layer that samples it repeats in [`Self::record_layer`].
    pub(crate) fn record_capture(
        &mut self,
        spec: ResourceSpec,
        levels: u16,
        region: ResolvedRect,
    ) -> ResourceId {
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
            // A level is built from the one below it and demanded by nobody: the sample that
            // decides how deep the chain is needed is a raster node's, with its own lod.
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
        capture
    }

    /// The capture a chain of `phase` samples, if one is in scope.
    ///
    /// Two answers, because the composite is the one chain that runs after its layer has left the
    /// stack: a pass inside the open layer samples the snapshot that layer opened with, and the
    /// chain that lands it samples that same snapshot one depth further in.
    pub(super) fn capture_in_scope(&self, phase: GroupPhase) -> Option<ResourceId> {
        let index = match phase {
            GroupPhase::Composite => self.layers.len(),
            GroupPhase::Surface | GroupPhase::Overlay => self.layers.len().checked_sub(1)?,
        };
        self.captures.get(index).copied().flatten()
    }
}

/// The next level of a capture: each axis halves, floored at one texel.
fn halve(region: ResolvedRect) -> ResolvedRect {
    ResolvedRect::builder()
        .x(region.x * 0.5)
        .y(region.y * 0.5)
        .width((region.width * 0.5).max(1.0))
        .height((region.height * 0.5).max(1.0))
        .build()
}

#[cfg(test)]
mod tests {
    use super::super::plan::GroupRecord;
    use super::*;

    fn region() -> ResolvedRect {
        ResolvedRect::builder()
            .x(10.0)
            .y(20.0)
            .width(100.0)
            .height(50.0)
            .build()
    }

    fn target(width: u32, height: u32) -> ResourceSpec {
        ResourceSpec {
            role: Role::Target,
            width,
            height,
            format: Format::Rgba16Float,
            mips: 0,
        }
    }

    fn capture(width: u32, height: u32, mips: u32) -> ResourceSpec {
        ResourceSpec {
            role: Role::Capture,
            mips,
            ..target(width, height)
        }
    }

    /// One fused group writing the phase's real target.
    fn raster() -> GroupRecord<'static> {
        GroupRecord {
            phase: GroupPhase::Surface,
            group: 0,
            passes: 1,
            region: Box::leak(Box::new(region())),
            target: Target::Surface,
            backdrop: None,
        }
    }

    #[test]
    fn a_capture_is_the_parent_copied_then_one_node_per_level() {
        let mut plan = FramePlan::new(320, 200);
        plan.record_capture(capture(320, 200, 3), 3, region());
        let nodes = plan.nodes();
        assert_eq!(nodes.len(), 4, "one copy plus one node per level built");
        assert_eq!(nodes[0].kind, NodeKind::Copy);
        assert_eq!(
            nodes[0].reads.len(),
            1,
            "the copy names the target it snapshots"
        );
        assert_eq!(
            nodes[0].reads[0].resource,
            ResourceId(0),
            "at depth 0 the parent is the frame's own target"
        );
        assert_eq!(
            nodes[0].reads[0].version,
            Version(0),
            "and the version it reads is the one the frame has produced so far"
        );
        for (index, node) in nodes.iter().enumerate().skip(1) {
            assert_eq!(
                node.kind,
                NodeKind::Downsample {
                    level: index as u16
                }
            );
            assert_eq!(node.reads.len(), 1);
            assert_eq!(node.reads[0].resource, node.writes[0].resource);
            assert_eq!(
                node.reads[0].version.0 + 1,
                node.writes[0].version.0,
                "each level is built from the one below it"
            );
        }
        let last = &nodes[3].region;
        assert!(
            last.width < nodes[1].region.width,
            "a level's region halves with the level"
        );
    }

    #[test]
    fn a_capture_sees_the_parent_layer_and_not_the_one_it_covers() {
        let mut plan = FramePlan::new(320, 200);
        plan.record_layer(0, target(300, 180), None);
        plan.record_group(raster());
        plan.record_capture(capture(320, 200, 1), 1, region());
        let copy = plan
            .nodes()
            .iter()
            .find(|node| node.kind == NodeKind::Copy)
            .expect("a copy node");
        assert_eq!(
            copy.reads.len(),
            1,
            "the copy names the target it snapshots"
        );
        assert_eq!(
            plan.spec(copy.reads[0].resource).width,
            300,
            "the snapshot is the open layer's pixels, before its own child is declared"
        );
    }
}
