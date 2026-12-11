// Responsibility: Tests for the `timeline=` grammar — the words, the two edges, and the errors.

use super::*;

fn edge(phase: Phase, percent: Option<f32>) -> Edge {
    Edge { phase, percent }
}

#[test]
fn the_source_word_alone_is_the_whole_crossing() {
    assert_eq!(parse("view"), Ok(Spec::default()));
}

#[test]
fn one_edge_names_a_whole_phase() {
    // Naming a phase names its whole extent: `view entry` is the reveal, `view exit` the departure.
    assert_eq!(
        parse("view entry"),
        Ok(Spec {
            start: edge(Phase::Entry, None),
            end: Edge::end_of(Phase::Entry),
        })
    );
}

#[test]
fn both_edges_with_percentages_are_read_in_order() {
    assert_eq!(
        parse("view entry 0% cover 40%"),
        Ok(Spec {
            start: edge(Phase::Entry, Some(0.0)),
            end: edge(Phase::Cover, Some(40.0)),
        })
    );
}

#[test]
fn a_phase_named_alone_carries_no_percentage() {
    let spec = parse("view contain exit").expect("parses");
    assert_eq!(spec.start, edge(Phase::Contain, None));
    assert_eq!(spec.end, edge(Phase::Exit, None));
}

#[test]
fn a_band_written_backwards_still_parses() {
    // A band is an interval: which edge was written first says nothing about direction, so the
    // resolver takes the interval. The grammar's job is the words, not a guess at intent.
    assert_eq!(
        parse("view exit 100% entry 0%"),
        Ok(Spec {
            start: edge(Phase::Exit, Some(100.0)),
            end: edge(Phase::Entry, Some(0.0)),
        })
    );
}

#[test]
fn words_ignore_case_and_underscores() {
    assert_eq!(
        parse("VIEW ENTRY"),
        Ok(Spec {
            start: edge(Phase::Entry, None),
            end: Edge::end_of(Phase::Entry),
        })
    );
}

#[test]
fn an_empty_declaration_says_what_the_first_word_is() {
    let error = parse("").unwrap_err();
    assert!(error.message().contains("names its source first"), "{error}");
    let error = parse("scroll").unwrap_err();
    assert!(error.message().contains("not a timeline source"), "{error}");
}

#[test]
fn an_unknown_phase_names_the_vocabulary() {
    let error = parse("view middle").unwrap_err();
    assert!(error.message().contains("`cover`, `entry`"), "{error}");
    assert_eq!(error.at(), 5);
}

#[test]
fn a_percentage_without_a_phase_says_what_it_belongs_to() {
    let error = parse("view 40%").unwrap_err();
    assert!(error.message().contains("belongs to a phase"), "{error}");
}

#[test]
fn a_percentage_out_of_range_is_refused() {
    let error = parse("view entry 120%").unwrap_err();
    assert!(error.message().contains("out of range"), "{error}");
    let error = parse("view entry -1%").unwrap_err();
    assert!(error.message().contains("out of range"), "{error}");
}

#[test]
fn a_percentage_that_is_not_a_number_is_refused() {
    let error = parse("view entry 4o%").unwrap_err();
    assert!(error.message().contains("is not a percentage"), "{error}");
}

#[test]
fn a_third_edge_is_one_too_many() {
    let error = parse("view entry contain exit").unwrap_err();
    assert!(error.message().contains("two edges and no more"), "{error}");
}

#[test]
fn an_edge_resolves_inside_its_phase_bounds() {
    let bounds = (0.2, 0.6);
    let close = |left: f32, right: f32| assert!((left - right).abs() < 1e-6, "{left} != {right}");
    close(edge(Phase::Contain, Some(0.0)).resolve(bounds, 0.0), 0.2);
    close(edge(Phase::Contain, Some(50.0)).resolve(bounds, 0.0), 0.4);
    close(edge(Phase::Contain, Some(100.0)).resolve(bounds, 0.0), 0.6);
    // No percentage written: the caller's default decides, which is how one parser serves both
    // ends of a band.
    close(edge(Phase::Contain, None).resolve(bounds, 0.0), 0.2);
    close(edge(Phase::Contain, None).resolve(bounds, 100.0), 0.6);
}
