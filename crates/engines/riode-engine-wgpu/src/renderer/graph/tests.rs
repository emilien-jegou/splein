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

#[test]
fn a_chain_inside_a_layer_writes_that_layer_not_the_surface() {
    let mut plan = FramePlan::new(320, 200);
    plan.record_layer(0, target(200, 120));
    plan.record_group(raster(0, 1, Target::Surface));
    let node = &plan.nodes()[0];
    assert_eq!(plan.spec(node.writes[0].resource).role, Role::Target);
    assert_eq!(plan.spec(node.writes[0].resource).width, 200, "the layer's own target");
    plan.record_layer_end(0);
    plan.record_group(raster(0, 1, Target::Surface));
    let node = &plan.nodes()[1];
    assert_eq!(
        plan.spec(node.writes[0].resource).width,
        320,
        "after the layer closes, a chain lands on the surface again"
    );
}

#[test]
fn a_capture_is_the_parent_copied_then_one_node_per_level() {
    let mut plan = FramePlan::new(320, 200);
    plan.record_capture(capture(320, 200, 3), 3, region());
    let nodes = plan.nodes();
    assert_eq!(nodes.len(), 4, "one copy plus one node per level built");
    assert_eq!(nodes[0].kind, NodeKind::Copy);
    assert_eq!(nodes[0].reads.len(), 1, "the copy names the target it snapshots");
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
        assert_eq!(node.kind, NodeKind::Downsample { level: index as u16 });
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
    plan.record_layer(0, target(300, 180));
    plan.record_group(raster(0, 1, Target::Surface));
    plan.record_capture(capture(320, 200, 1), 1, region());
    let copy = plan
        .nodes()
        .iter()
        .find(|node| node.kind == NodeKind::Copy)
        .expect("a copy node");
    assert_eq!(copy.reads.len(), 1, "the copy names the target it snapshots");
    assert_eq!(
        plan.spec(copy.reads[0].resource).width,
        300,
        "the snapshot is the open layer's pixels, before its own child is declared"
    );
}

#[test]
fn a_split_chain_inside_a_layer_gets_a_pair_of_its_own() {
    let mut plan = FramePlan::new(320, 200);
    let outer = plan.census().bytes;
    plan.record_layer(0, target(200, 120));
    plan.record_group(raster(0, 2, Target::Scratch { parity: 0 }));
    plan.record_group(raster(1, 3, Target::Surface));
    let nodes = plan.nodes();
    let half = nodes[0].writes[0].resource;
    assert_eq!(
        plan.spec(half).width,
        200,
        "the pair is sized like the layer the chain draws into, not the surface"
    );
    assert_eq!(
        nodes[1].reads[0].resource, half,
        "the last group continues the half its predecessor wrote, at this depth"
    );
    assert_eq!(nodes[1].reads[0].version, nodes[0].writes[0].version);
    assert!(
        plan.census().bytes > outer,
        "a second pair is transient memory the frame really allocates"
    );

    // The depth-0 pair is untouched: the surface chain still has its own two halves.
    plan.record_layer_end(0);
    plan.record_group(raster(0, 2, Target::Scratch { parity: 0 }));
    plan.record_group(raster(1, 1, Target::Surface));
    let nodes = plan.nodes();
    assert_eq!(
        plan.spec(nodes[2].writes[0].resource).width,
        320,
        "after the layer closes, a split surface chain uses the surface-sized pair again"
    );
    assert_ne!(
        nodes[2].writes[0].resource,
        half,
        "an inner chain's halves are not the outer chain's halves"
    );
}

#[test]
fn a_nested_chain_does_not_reuse_the_pair_above_it() {
    let mut plan = FramePlan::new(320, 200);
    plan.record_layer(0, target(300, 180));
    plan.record_layer(1, target(200, 120));
    plan.record_group(raster(0, 2, Target::Scratch { parity: 0 }));
    plan.record_group(raster(1, 1, Target::Surface));
    let inner = plan.nodes()[0].writes[0].resource;
    plan.record_layer_end(1);
    plan.record_group(raster(0, 2, Target::Scratch { parity: 0 }));
    plan.record_group(raster(1, 1, Target::Surface));
    let outer = plan.nodes()[2].writes[0].resource;
    assert_ne!(inner, outer, "two depths, two pairs");
    assert_eq!(plan.spec(inner).width, 200, "sized to the depth-2 target");
    assert_eq!(plan.spec(outer).width, 300, "sized to the depth-1 target");
}

#[test]
fn a_fused_chain_declares_no_pair_of_its_own() {
    let mut plan = FramePlan::new(320, 200);
    let before = plan.census().bytes;
    plan.record_layer(0, target(200, 120));
    plan.record_group(raster(0, 1, Target::Surface));
    plan.record_layer_end(0);
    assert_eq!(
        plan.census().bytes,
        before,
        "a one-group chain never touches a scratch half, so no pair is declared for it"
    );
}

#[test]
fn a_layer_end_drops_every_depth_at_or_below_it() {
    let mut plan = FramePlan::new(320, 200);
    plan.record_layer(0, target(300, 180));
    plan.record_layer(1, target(200, 120));
    plan.record_layer_end(1);
    plan.record_group(raster(0, 1, Target::Surface));
    assert_eq!(
        plan.spec(plan.nodes()[0].writes[0].resource).width,
        300,
        "one level closed, so the chain lands on the layer below it"
    );
}
