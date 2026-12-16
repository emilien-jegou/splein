// Responsibility: Verifies shared backdrop-capture planning and invalidation.

use super::super::capture_share::CaptureShare;
use super::super::layer_ops::test_support::SamplingReader;
use super::*;

/// One card: a layer whose composite reads the backdrop, and the composite that closes it.
fn card(x: f32, reach: f32) -> [Op; 2] {
    let region = ResolvedRect::builder()
        .x(x)
        .y(40.0)
        .width(120.0)
        .height(80.0)
        .build();
    let content = region;
    let paint = LayerPaint {
        composite: Some(riode_core::foundation::Chain::from(SamplingReader(reach))),
        ..LayerPaint::default()
    };
    [
        Op::BeginLayer {
            mask_cut: riode_core::scene::command::MaskCut::Surface,
            id: riode_core::scene::command::LayerId::from_packed(0),
            region,
            content,
            scissor: None,
            paint: paint.clone(),
            fresh: true,
            clear_start: 0,
            clear_count: 0,
            revision: 1,
            ordinal: 0,
            cacheable: true,
        },
        Op::EndLayer {
            start: 0,
            count: 0,
            scissor: None,
            region,
            content,
            paint,
        },
    ]
}

/// The rect a card's own passes read: what a dedicated copy would have to cover.
fn own_rect(x: f32, reach: f32, scale: f32) -> ResolvedRect {
    let region = ResolvedRect::builder()
        .x(x)
        .y(40.0)
        .width(120.0)
        .height(80.0)
        .build();
    let paint = LayerPaint {
        composite: Some(riode_core::foundation::Chain::from(SamplingReader(reach))),
        ..LayerPaint::default()
    };
    ScenePassExecutor::backdrop_rect(&paint, &region, &region, scale)
}

/// II.3 `pooled_equals_dedicated`: reuse changes the copies a frame pays for, never the pixels
/// it reads.
///
/// Two readings of the same two cards are compared. Pooled: nothing paints between them, so the
/// plan puts both in one group and the second reads the first's snapshot. Dedicated: a root
/// composite lands between them — the write the ledger measures cards against — so the plan
/// gives each its own copy. What must not move between the two is the rect each card reads:
/// that rect is its own `backdrop_rect` either way, and it is inside the group's copy in the
/// pooled case, which is the whole of "reuse leaks nothing".
#[test]
fn pooled_captures_read_the_same_rects_a_dedicated_copy_would() {
    let mut pooled = Vec::new();
    pooled.extend(card(100.0, 18.0));
    pooled.extend(card(400.0, 18.0));
    let plan = capture_plan(&pooled, 1.0, 1024, 760);
    assert_eq!(
        plan.groups.len(),
        1,
        "two cards over one backdrop made two copies"
    );
    assert_eq!(
        plan.groups[0].members, 2,
        "the second card did not join the snapshot"
    );
    for x in [100.0, 400.0] {
        let own = own_rect(x, 18.0, 1.0);
        assert!(
            plan.groups[0].rect.contains_rect(&own),
            "the shared copy does not cover what card {x} reads: {own:?} outside {:?}",
            plan.groups[0].rect
        );
    }

    // A root composite between the two cards is a write to the target they capture, so the
    // plan gives each card a copy of its own.
    let mut dedicated = Vec::new();
    dedicated.extend(card(100.0, 18.0));
    dedicated.push(Op::EndLayer {
        start: 0,
        count: 0,
        scissor: None,
        region: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(1024.0)
            .height(760.0)
            .build(),
        content: ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(1024.0)
            .height(760.0)
            .build(),
        paint: LayerPaint::default(),
    });
    dedicated.extend(card(400.0, 18.0));
    let plan = capture_plan(&dedicated, 1.0, 1024, 760);
    assert_eq!(
        plan.groups.len(),
        2,
        "a write between the cards left them sharing a copy"
    );
    assert_eq!(plan.groups[0].members, 1);
    assert_eq!(plan.groups[1].members, 1);
    // Dedicated means: the copy is exactly the card's own box.
    assert_eq!(plan.groups[1].rect, own_rect(400.0, 18.0, 1.0));

    // And the ledger agrees about which case it is, on the same rects: a snapshot that holds
    // the box answers yes, a write inside it turns that into no.
    let rect = own_rect(400.0, 18.0, 1.0);
    let mut share = CaptureShare::new();
    assert!(
        !share.holds(0, 0, &rect, 1),
        "an empty ledger claimed a snapshot"
    );
    share.captured(0, 0, rect, 1);
    assert!(
        share.holds(0, 0, &rect, 1),
        "a snapshot that holds the rect was declined"
    );
    share.note_write(
        ResolvedRect::builder()
            .x(410.0)
            .y(50.0)
            .width(8.0)
            .height(8.0)
            .build(),
    );
    assert!(
        !share.holds(0, 0, &rect, 1),
        "a write inside the rect did not spoil the snapshot"
    );
}
