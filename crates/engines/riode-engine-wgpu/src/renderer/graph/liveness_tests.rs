// Responsibility: Pins what a backdrop read records and what level liveness reports about it.

use super::plan::GroupRecord;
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

/// A group of `phase` that samples a capture at level `lod`.
fn reading(phase: GroupPhase, group: u16, lod: f32) -> GroupRecord<'static> {
    GroupRecord {
        phase,
        group,
        passes: 1,
        region: Box::leak(Box::new(region())),
        target: Target::Surface,
        backdrop: Some(BackdropRead { lod }),
    }
}

fn plain(group: u16) -> GroupRecord<'static> {
    GroupRecord {
        backdrop: None,
        ..reading(GroupPhase::Surface, group, 0.0)
    }
}

#[test]
fn a_backdrop_reading_group_names_the_level_it_samples() {
    let mut plan = FramePlan::new(320, 200);
    let snapshot = plan.record_capture(capture(320, 200, 3), 3, region());
    plan.record_layer(0, target(300, 180), Some(snapshot));
    plan.record_group(reading(GroupPhase::Surface, 0, 2.4));
    let read = plan
        .nodes()
        .last()
        .expect("the group")
        .reads
        .iter()
        .find(|read| read.resource == snapshot)
        .expect("a backdrop-reading chain names the capture it samples");
    assert_eq!(
        read.lod,
        Some(2.4),
        "the level is the one the pass lands on"
    );
    assert_eq!(
        plan.levels_live(),
        vec![LevelLive {
            built: 4,
            read: Some(3)
        }],
        "a 2.4 sample reads level 3, and the frame built levels 0..=3"
    );
}

#[test]
fn a_chain_that_reads_no_capture_names_no_level() {
    let mut plan = FramePlan::new(320, 200);
    let snapshot = plan.record_capture(capture(320, 200, 4), 4, region());
    plan.record_layer(0, target(300, 180), Some(snapshot));
    plan.record_group(plain(0));
    assert!(
        plan.nodes()
            .last()
            .expect("the group")
            .reads
            .iter()
            .all(|read| read.resource != snapshot),
        "a plain chain samples nothing, so it records no capture read"
    );
    assert_eq!(
        plan.levels_live(),
        vec![LevelLive {
            built: 5,
            read: None
        }],
        "five levels built and none of them read is the finding, not a live chain"
    );
    let census = plan.census();
    assert_eq!(census.levels_built, 5);
    assert_eq!(census.levels_read, 0);
}

#[test]
fn the_levels_a_chain_never_reaches_are_what_liveness_reports() {
    let mut plan = FramePlan::new(1024, 760);
    let snapshot = plan.record_capture(capture(1024, 760, 6), 6, region());
    plan.record_layer(0, target(300, 200), Some(snapshot));
    // A 3.512-texel sigma reads level 1, so six levels of chain are five passes too many.
    plan.record_group(reading(GroupPhase::Surface, 0, 1.0));
    let census = plan.census();
    assert_eq!(
        census.levels_built, 7,
        "level 0 plus six downsampled levels"
    );
    assert_eq!(
        census.levels_read, 2,
        "levels 0 and 1 are the only ones a read reaches"
    );
}

#[test]
fn the_composite_of_a_closed_layer_samples_that_layers_capture() {
    let mut plan = FramePlan::new(320, 200);
    let snapshot = plan.record_capture(capture(320, 200, 2), 2, region());
    plan.record_layer(0, target(300, 180), Some(snapshot));
    // The composite runs once the layer has left the stack: its snapshot is still the one the
    // chain it lands samples, not the parent's.
    plan.record_layer_end(0);
    plan.record_group(reading(GroupPhase::Composite, 0, 1.0));
    let read = plan
        .nodes()
        .last()
        .expect("the composite")
        .reads
        .iter()
        .find(|read| read.resource == snapshot)
        .expect("the composite names the snapshot it samples");
    assert_eq!(read.lod, Some(1.0));
}

#[test]
fn the_plan_decides_the_chain_schedule() {
    let mut plan = FramePlan::new(320, 200);
    let chain = plan.plan_chain(GroupPhase::Surface, &LayerPaint::default(), region(), None);
    assert_eq!(chain.groups(), 1, "an empty paint is one fused group");
    assert_eq!(
        chain.targets().collect::<Vec<_>>(),
        vec![(0, Target::Surface)],
        "the last group lands on the phase's real target"
    );
}

#[test]
fn a_split_chain_ping_pongs_and_lands() {
    assert_eq!(chain_target(0, 3), Target::Scratch { parity: 0 });
    assert_eq!(chain_target(1, 3), Target::Scratch { parity: 1 });
    assert_eq!(chain_target(2, 3), Target::Surface);
    assert_eq!(
        ChainPlan::new(2).targets().collect::<Vec<_>>(),
        vec![(0, Target::Scratch { parity: 0 }), (1, Target::Surface)]
    );
}

#[test]
fn two_captures_that_never_overlap_price_the_alias_gain() {
    let mut plan = FramePlan::new(320, 200);
    let first = plan.record_capture(capture(320, 200, 2), 2, region());
    plan.record_layer(0, target(300, 180), Some(first));
    plan.record_group(reading(GroupPhase::Surface, 0, 1.0));
    plan.record_layer_end(0);
    // The first chain is fully consumed before the second is copied, so one arena could serve
    // both: the peak is one chain and the sum is two.
    let second = plan.record_capture(capture(320, 200, 2), 2, region());
    plan.record_layer(0, target(300, 180), Some(second));
    plan.record_group(reading(GroupPhase::Surface, 0, 1.0));
    let census = plan.census();
    let one_chain = capture(320, 200, 2).bytes();
    // `transient_bytes` counts the surface's ping-pong pair as well, which this frame declared
    // and never wrote; the peak only counts what was touched.
    let pair = 2 * 320 * 200 * 8;
    assert_eq!(census.bytes, pair + 2 * one_chain, "two chains allocated");
    assert_eq!(
        census.peak_bytes, one_chain,
        "and never resident at the same time: the whole second chain is the alias gain"
    );
}

#[test]
fn a_version_a_later_node_reads_stays_resident() {
    let mut plan = FramePlan::new(320, 200);
    let snapshot = plan.record_capture(capture(320, 200, 1), 1, region());
    plan.record_layer(0, target(300, 180), Some(snapshot));
    // Two chains inside the same depth: the second samples the capture after the first, so the
    // sharp level's span runs through both reads and the chain cannot be given back early.
    plan.record_group(reading(GroupPhase::Surface, 0, 1.0));
    plan.record_layer_end(0);
    plan.record_group(reading(GroupPhase::Composite, 0, 1.0));
    let census = plan.census();
    assert_eq!(
        census.peak_bytes,
        capture(320, 200, 1).bytes(),
        "level 0 is whole and level 1 is whole, so a chain that is read twice peaks at itself"
    );
}
