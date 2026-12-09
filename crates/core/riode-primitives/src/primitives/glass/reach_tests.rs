// Responsibility: Proof that the displacement glass writes is the displacement it declares — the
// sampling reach the engine grows the capture by.

use riode::foundation::{Geo, Pass};

use crate::primitives::glass::baseline::SPLAY_SPAN;
use crate::primitives::glass::Glass;

const GEO: Geo = Geo {
    size: [200.0, 120.0],
    corners: [0.0; 4],
    exponent: 0.0,
};

/// A glass with every displacement at zero: what is left is the one logical px of slack.
fn flat() -> Glass {
    Glass::builder().refraction(0.0).frost(0.0).splay(0.0).build()
}

#[test]
fn a_glass_that_does_not_displace_still_declares_its_edge() {
    let reach = flat().reach(&GEO).inset;
    assert!((reach.top - 1.0).abs() < 0.01, "reach was {reach:?}");
}

/// Splay carries a sample sideways along the edge: the point's distance from that edge's own
/// midpoint, times the span, times the setting. At the corner of a 200×120 box that is
/// `100 × 0.2 × 1.0` logical px *outward*, so the capture has to be that much wider or the tap
/// that a full-splay corner makes is clamped to the edge it is trying to look past.
#[test]
fn splay_widens_the_declared_reach_by_the_distance_it_carries_a_sample() {
    let splayed = Glass::builder()
        .refraction(0.0)
        .frost(0.0)
        .splay(100.0)
        .build();
    let reach = splayed.reach(&GEO).inset;
    let expected = 1.0 + 100.0 * SPLAY_SPAN;
    assert!(
        (reach.right - expected).abs() < 0.01,
        "a full splay on a 200×120 box reaches {} px, not {expected}: the tangential displacement \
         is a sample taken outside the box and nothing grows the capture for it",
        reach.right
    );
}

/// The refraction and the splay are two displacements, not a choice: a glass that does both reaches
/// as far as both.
#[test]
fn refraction_and_splay_add() {
    let both = Glass::builder()
        .refraction(100.0)
        .frost(0.0)
        .splay(100.0)
        .build();
    let lens = Glass::builder()
        .refraction(100.0)
        .frost(0.0)
        .splay(0.0)
        .build();
    let added = both.reach(&GEO).inset.right - lens.reach(&GEO).inset.right;
    assert!(
        (added - 100.0 * SPLAY_SPAN).abs() < 0.01,
        "the splay added {added} px on top of the lens, not {}",
        100.0 * SPLAY_SPAN
    );
}
