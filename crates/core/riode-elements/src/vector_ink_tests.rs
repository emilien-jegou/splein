// Responsibility: Proof that a `<vec>` says how far its stroke ribbon paints past the path, which is
// the only fact that keeps a chunk's cull rect and a damage rect around the ink it really draws.

use super::*;
use riode_core::tree::{LeafAdapter, NodeState, NodeStyle, Primitive};

/// A 4 px stroke is a 2 px ribbon either side of the path, and a mitre at the SVG limit of 4 reaches
/// twice the half-width further. So the ribbon's bound is `4 × (width / 2)`, and the path may sit on
/// the box edge: anything less leaves the outer band outside every rect the node is measured by.
#[test]
fn a_stroked_path_reports_the_mitre_bound() {
    let adapter = LeafAdapter::new(VectorShape, config_with_stroke(4.0));
    let reach = adapter.ink_reach(&NodeStyle::default(), &NodeState::default());
    assert!(
        (reach - 8.0).abs() < 0.01,
        "a 4 px stroke reaches {reach}, not 8: the ribbon is drawn half outside the path and its \
         mitres go further still"
    );
}

/// A dash changes where the ribbon is painted, not how wide it is.
#[test]
fn a_dashed_stroke_reaches_the_same() {
    let mut config = config_with_stroke(6.0);
    config.stroke.as_mut().expect("stroke").dash = [4.0, 2.0, 0.0, 0.0];
    config.stroke.as_mut().expect("stroke").dash_len = 2;
    let adapter = LeafAdapter::new(VectorShape, config);
    let reach = adapter.ink_reach(&NodeStyle::default(), &NodeState::default());
    assert!((reach - 12.0).abs() < 0.01, "reach was {reach}");
}

/// A fill-only path paints inside its box, so it reaches nothing past it.
#[test]
fn a_filled_path_reaches_nothing() {
    let adapter = LeafAdapter::new(
        VectorShape,
        VectorConfig {
            path: std::sync::Arc::new(
                riode_core::foundation::path::PathData::parse("M 0 0 L 100 0 L 100 50 Z")
                    .expect("path"),
            ),
            fill: riode_core::foundation::Color::BLACK,
            stroke: None,
        },
    );
    assert_eq!(
        adapter.ink_reach(&NodeStyle::default(), &NodeState::default()),
        0.0
    );
}

fn config_with_stroke(width: f32) -> VectorConfig {
    VectorConfig {
        path: std::sync::Arc::new(
            riode_core::foundation::path::PathData::parse("M 0 0 L 100 0 L 100 50 Z").expect("path"),
        ),
        fill: riode_core::foundation::Color::BLACK,
        stroke: Some(riode_core::foundation::path::PathStroke::new(
            width,
            riode_core::foundation::Color::WHITE,
        )),
    }
}
