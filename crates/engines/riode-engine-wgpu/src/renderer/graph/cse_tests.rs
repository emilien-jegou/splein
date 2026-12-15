// Responsibility: The cse guard: identical nodes are reported, and nothing else is.

use super::plan::GroupRecord;
use super::*;

fn region_at(x: f32, y: f32) -> ResolvedRect {
    ResolvedRect::builder()
        .x(x)
        .y(y)
        .width(100.0)
        .height(50.0)
        .build()
}

fn raster_at(group: u16, passes: u16, region: ResolvedRect) -> GroupRecord<'static> {
    GroupRecord {
        phase: GroupPhase::Surface,
        group,
        passes,
        region: Box::leak(Box::new(region)),
        target: Target::Surface,
        backdrop: None,
    }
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

#[test]
fn the_same_work_in_two_layers_is_a_finding() {
    let mut plan = FramePlan::new(320, 200);
    plan.record_layer(0, layer_spec(), None);
    plan.record_group(raster_at(0, 1, region_at(10.0, 20.0)));
    plan.record_layer(1, layer_spec(), None);
    plan.record_group(raster_at(0, 1, region_at(10.0, 20.0)));
    assert_eq!(plan.cse_findings(), vec![(0, 1)]);
    assert_eq!(plan.census().cse, 1);
}

#[test]
fn the_guard_stays_quiet_when_the_work_is_not_a_duplicate() {
    // Sequential draws onto one target write the same resource: an accumulation, not a
    // duplicate, however equal the work looks.
    let mut plan = FramePlan::new(320, 200);
    plan.record_group(raster_at(0, 1, region_at(10.0, 20.0)));
    plan.record_group(raster_at(0, 1, region_at(10.0, 20.0)));
    assert!(plan.cse_findings().is_empty());
    // Other pixels, or a different pass count: different work.
    let mut plan = FramePlan::new(320, 200);
    plan.record_layer(0, layer_spec(), None);
    plan.record_group(raster_at(0, 1, region_at(10.0, 20.0)));
    plan.record_layer(1, layer_spec(), None);
    plan.record_group(raster_at(0, 1, region_at(10.0, 21.0)));
    plan.record_group(raster_at(0, 2, region_at(10.0, 20.0)));
    assert!(plan.cse_findings().is_empty());
}
