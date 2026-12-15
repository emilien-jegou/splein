// Responsibility: The alias measurement: what packs, and what the packed total says.

use super::plan::GroupRecord;
use super::*;

fn region() -> ResolvedRect {
    ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(64.0)
        .height(64.0)
        .build()
}

fn layer_spec() -> ResourceSpec {
    ResourceSpec {
        role: Role::Target,
        width: 300,
        height: 200,
        format: Format::Rgba16Float,
        mips: 0,
    }
}

fn capture_spec() -> ResourceSpec {
    ResourceSpec {
        role: Role::Capture,
        width: 64,
        height: 64,
        format: Format::Rgba16Float,
        mips: 0,
    }
}

fn reading(group: u16) -> GroupRecord<'static> {
    GroupRecord {
        phase: GroupPhase::Surface,
        group,
        passes: 1,
        region: Box::leak(Box::new(region())),
        target: Target::Surface,
        backdrop: Some(BackdropRead { lod: 0.0 }),
    }
}

fn plain(group: u16) -> GroupRecord<'static> {
    GroupRecord {
        backdrop: None,
        ..reading(group)
    }
}

#[test]
fn two_captures_that_never_overlap_pack_into_one_class() {
    let mut plan = FramePlan::new(320, 200);
    // The first capture is opened, read by its layer's group, and its layer closes before the
    // second capture exists: the spans never touch.
    let first = plan.record_capture(capture_spec(), 0, region());
    plan.record_layer(0, layer_spec(), Some(first));
    plan.record_group(reading(0));
    plan.record_layer_end(0);
    let second = plan.record_capture(capture_spec(), 0, region());
    plan.record_layer(0, layer_spec(), Some(second));
    plan.record_group(reading(0));
    let bytes = capture_spec().bytes();
    // `bytes` also counts the frame's scratch pair (declared in `FramePlan::new`, untouched
    // here), so the exact total is not asserted; the packed total is.
    assert_eq!(
        plan.census().packed_bytes,
        bytes,
        "one class bin serves both captures: the second reuses the first's dead span"
    );
    assert!(plan.census().bytes >= 2 * bytes);
}

#[test]
fn overlapping_captures_do_not_pack() {
    let mut plan = FramePlan::new(320, 200);
    let first = plan.record_capture(capture_spec(), 0, region());
    let second = plan.record_capture(capture_spec(), 0, region());
    // One node that touches both while both are current: the spans overlap, and no bin can
    // serve the two of them.
    let version = |resource: ResourceId| plan.current(resource);
    plan.nodes.push(Node {
        kind: NodeKind::Raster {
            phase: GroupPhase::Surface,
            group: 0,
        },
        reads: vec![
            Read {
                resource: first,
                version: version(first),
                region: Some(region()),
                lod: Some(0.0),
            },
            Read {
                resource: second,
                version: version(second),
                region: Some(region()),
                lod: Some(0.0),
            },
        ],
        writes: Vec::new(),
        region: region(),
        passes: 1,
    });
    let bytes = capture_spec().bytes();
    assert_eq!(plan.census().packed_bytes, 2 * bytes);
}

#[test]
fn targets_stay_out_of_the_packing() {
    let mut plan = FramePlan::new(320, 200);
    plan.record_layer(0, layer_spec(), None);
    plan.record_group(plain(0));
    assert_eq!(
        plan.census().packed_bytes,
        0,
        "a layer's content draws, it is not packed"
    );
}

#[test]
fn a_different_class_does_not_pack() {
    let mut plan = FramePlan::new(320, 200);
    let small = plan.record_capture(capture_spec(), 0, region());
    plan.record_layer(0, layer_spec(), Some(small));
    plan.record_group(reading(0));
    plan.record_layer_end(0);
    let big_spec = ResourceSpec {
        width: 128,
        height: 64,
        ..capture_spec()
    };
    let big = plan.record_capture(big_spec, 0, region());
    plan.record_layer(0, layer_spec(), Some(big));
    plan.record_group(reading(0));
    assert_eq!(
        plan.census().packed_bytes,
        capture_spec().bytes() + big_spec.bytes(),
        "64-texel and 128-texel classes are different bins, however dead one span is"
    );
}
