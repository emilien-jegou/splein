// Responsibility: Pins the drag grammar's vocabulary, its defaults and the offsets it reports.

use super::*;
use riode_grammar::transition::{Mode, Preset, Spring};

#[test]
fn an_empty_spec_is_the_plain_horizontal_drag() {
    let spec = parse("").expect("an empty spec is legal");
    assert_eq!(spec, Spec::default());
    assert_eq!(spec.axis, Axis::X);
    assert_eq!(spec.elastic, 0.0, "no give unless asked");
    assert!(!spec.momentum);
    assert!(spec.snap.is_empty());
    assert_eq!(spec.bounds, None);
}

#[test]
fn the_flagship_sentence_reads_as_one_value() {
    let spec = parse("x snap=0,110,220 elastic=0.15 momentum").expect("parses");
    assert_eq!(spec.axis, Axis::X);
    assert_eq!(spec.snap, vec![0.0, 110.0, 220.0]);
    assert_eq!(spec.elastic, 0.15);
    assert!(spec.momentum);
}

#[test]
fn the_axis_reads_as_a_word_or_as_a_parameter() {
    assert_eq!(parse("y").expect("parses").axis, Axis::Y);
    assert_eq!(parse("vertical").expect("parses").axis, Axis::Y);
    assert_eq!(parse("axis=y").expect("parses").axis, Axis::Y);
    assert_eq!(parse("axis=horizontal").expect("parses").axis, Axis::X);
}

#[test]
fn bounds_take_either_separator_and_are_ordered() {
    assert_eq!(
        parse("bounds=0,120").expect("parses").bounds,
        Some((0.0, 120.0))
    );
    assert_eq!(
        parse("bounds=0..120").expect("parses").bounds,
        Some((0.0, 120.0))
    );
    assert_eq!(
        parse("bounds=120,0").expect("parses").bounds,
        Some((0.0, 120.0)),
        "a range built the wrong way round is ordered, not refused"
    );
}

#[test]
fn a_nested_transition_is_the_transition_grammar() {
    let spec = parse("x transition=spring:bounce=0.4:duration=0.6").expect("parses");
    let inner = spec.transition.expect("the transition parsed");
    let Mode::Spring(Spring::Physics(physics)) = inner.mode else {
        panic!("expected resolved spring physics, found {:?}", inner.mode);
    };
    assert!(physics.damping > 0.0);
    assert_eq!(
        parse("x transition=spring:smooth")
            .expect("parses")
            .transition,
        Some(transition::Spec {
            mode: Mode::Spring(Spring::Preset(Preset::Smooth))
        }),
        "a preset stays a preset inside a spec too"
    );
}

#[test]
fn a_malformed_spec_says_which_word_and_where() {
    let snap = parse("x snap=0,zzz,220").unwrap_err();
    assert_eq!(snap.at(), 9, "`zzz` starts at byte 9");
    assert!(snap.message().contains("zzz"), "{}", snap.message());
    assert!(parse("spin").is_err(), "an unknown word");
    assert!(parse("x drag=1").is_err(), "an unknown key");
    assert!(parse("x elastic=0.15 elastic=0.2").is_err(), "stated twice");
    assert!(parse("x elastic=2").is_err(), "elastic is a fraction");
    assert!(parse("x bounds=0").is_err(), "bounds is a pair");
    assert!(parse("x transition=nope").is_err(), "the inner grammar");
}
