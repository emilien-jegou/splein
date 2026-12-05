// Responsibility: Pins the drag spec's chain, its defaults, and that the grammar twin builds the
// same record.

use super::*;
use riode_core::anim::{Ease, Spring};

#[test]
fn a_default_spec_is_the_plain_horizontal_drag() {
    let spec = DragSpec::default();
    assert_eq!(spec.axis, DragAxis::X);
    assert_eq!(spec.transition, None, "the snappy spring is the default");
    assert!(spec.snap.is_empty());
    assert_eq!(spec.bounds, None);
    assert!(!spec.momentum);
    assert_eq!(spec.elastic, 0.0, "no give unless asked");
}

#[test]
fn the_chain_names_every_decision() {
    let spec = DragSpec::default()
        .axis(DragAxis::Y)
        .snap([0.0, 110.0, 220.0])
        .bounds(0.0, 220.0)
        .elastic(0.15)
        .momentum()
        .transition(Transition::spring(Spring::smooth()));
    assert_eq!(spec.axis, DragAxis::Y);
    assert_eq!(spec.snap, vec![0.0, 110.0, 220.0]);
    assert_eq!(spec.bounds, Some((0.0, 220.0)));
    assert_eq!(spec.elastic, 0.15);
    assert!(spec.momentum);
    assert_eq!(spec.transition, Some(Transition::spring(Spring::smooth())));
}

#[test]
fn the_grammar_builds_the_same_record_as_the_chain() {
    let parsed: DragSpec = "x snap=0,110,220 elastic=0.15 momentum"
        .parse()
        .expect("the grammar parses");
    let chained = DragSpec::default()
        .snap([0.0, 110.0, 220.0])
        .elastic(0.15)
        .momentum();
    assert_eq!(parsed, chained);
    assert_eq!(
        "y transition=spring:smooth".parse::<DragSpec>().expect("parses").transition,
        Some(Transition::spring(Spring::smooth()))
    );
    assert_eq!(
        "y transition=0.2s".parse::<DragSpec>().expect("parses").transition,
        Some(Transition::ease(0.2, Ease::OutCubic))
    );
}

#[test]
fn a_bad_spelling_is_an_error_not_a_default() {
    let error = "x snap=0,zebra".parse::<DragSpec>().unwrap_err();
    assert!(error.message().contains("zebra"), "{}", error.message());
    assert_eq!(error.at(), 9, "`zebra` starts at byte 9");
}
