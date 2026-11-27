// Responsibility: Pins what the recorder produces and what the census reports about it.

use super::plan::{GroupRecord, Target};
use super::*;

fn region() -> ResolvedRect {
    ResolvedRect::new(10.0, 20.0, 100.0, 50.0)
}

fn raster(group: u16, passes: u16, target: Target) -> GroupRecord<'static> {
    GroupRecord {
        phase: GroupPhase::Surface,
        group,
        passes,
        region: Box::leak(Box::new(region())),
        target,
    }
}

#[test]
fn one_group_is_one_node_and_one_draw() {
    let mut plan = FramePlan::new(320, 200);
    plan.record_group(raster(0, 1, Target::Surface));
    let census = plan.census();
    assert_eq!(census.nodes, 1, "a fused chain is one draw");
    assert_eq!(census.passes, 1);
    assert!(
        plan.nodes()[0].reads.is_empty(),
        "a first group continues the target's own contents; it reads no earlier version"
    );
}

#[test]
fn a_split_chain_reads_the_half_its_predecessor_wrote() {
    let mut plan = FramePlan::new(320, 200);
    plan.record_group(raster(0, 2, Target::Scratch { parity: 0 }));
    plan.record_group(raster(1, 3, Target::Surface));
    let nodes = plan.nodes();
    assert_eq!(nodes.len(), 2, "a split chain is one draw per group");
    assert_eq!(nodes.iter().map(|node| node.passes).sum::<u16>(), 5);
    assert_eq!(nodes[1].reads.len(), 1, "group 1 continues group 0");
    assert_eq!(nodes[1].reads[0].resource, nodes[0].writes[0].resource);
    assert_eq!(nodes[1].reads[0].version, nodes[0].writes[0].version);
    assert_eq!(
        plan.spec(nodes[1].writes[0].resource).role,
        Role::Target,
        "only the last group lands on the phase's real target"
    );
}

#[test]
fn the_same_target_written_twice_takes_two_versions() {
    let mut plan = FramePlan::new(64, 64);
    plan.record_group(raster(0, 1, Target::Surface));
    plan.record_group(raster(1, 1, Target::Surface));
    let nodes = plan.nodes();
    assert_eq!(nodes[0].writes[0].resource, nodes[1].writes[0].resource);
    assert_eq!(nodes[0].writes[0].version, Version(0));
    assert_eq!(nodes[1].writes[0].version, Version(1));
    assert_eq!(
        nodes[1].reads.len(),
        1,
        "a second group on the surface still continues the first"
    );
}

#[test]
fn the_census_counts_the_transient_bytes_of_the_whole_mip_chain() {
    let plan = FramePlan::new(64, 64);
    // The surface is the frame's own target, not a transient: two scratch halves of 64x64x8.
    assert_eq!(plan.census().bytes, 2 * 64 * 64 * 8);

    let spec = ResourceSpec {
        role: Role::Scratch,
        width: 8,
        height: 8,
        format: Format::Rgba16Float,
        mips: 2,
    };
    assert_eq!(spec.bytes(), (8 * 8 + 4 * 4 + 2 * 2) * 8, "3 levels, halving");
}

#[test]
fn the_dump_names_the_nodes_and_their_counts() {
    let mut plan = FramePlan::new(320, 200);
    plan.record_group(raster(0, 4, Target::Surface));
    let text = dump(&plan);
    assert!(text.contains("nodes=1"), "{text}");
    assert!(text.contains("passes=4"), "{text}");
    assert!(text.contains("Raster"), "{text}");
}
