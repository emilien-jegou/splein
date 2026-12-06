// Responsibility: Tests for the scroll band — the crossing formula, the three phase boundaries,
// and the fractions a declared band answers.

use super::*;
use riode_grammar::timeline::Spec;

/// A box 100 px tall in a 300 px viewport: `span = 400`, so `entry` is `0..0.25` and
/// `contain` is `0.25..0.75`.
const BOX: f32 = 100.0;
const VIEWPORT: f32 = 300.0;

fn range(text: &str) -> TimelineRange {
    TimelineRange::new(riode_grammar::timeline::parse(text).expect("parses"))
}

fn close(left: f32, right: f32) {
    assert!((left - right).abs() < 1e-6, "{left} != {right}");
}

#[test]
fn the_crossing_runs_from_entering_to_gone() {
    // Start edge at the viewport's end edge.
    close(crossing(VIEWPORT, BOX, VIEWPORT), 0.0);
    // End edge at the viewport's start edge.
    close(crossing(-BOX, BOX, VIEWPORT), 1.0);
    // Fully inside.
    close(crossing(VIEWPORT - BOX, BOX, VIEWPORT), 0.25);
    // Above the viewport and below it both clamp.
    close(crossing(VIEWPORT + 50.0, BOX, VIEWPORT), 0.0);
    close(crossing(-200.0, BOX, VIEWPORT), 1.0);
}

#[test]
fn a_degenerate_span_cannot_divide_by_zero() {
    // A zero-height box in a zero-height viewport still answers a number in range.
    let value = crossing(0.0, 0.0, 0.0);
    assert!((0.0..=1.0).contains(&value), "{value}");
}

#[test]
fn the_phases_split_the_crossing_at_the_two_measurable_edges() {
    close(range("view entry").band(BOX, VIEWPORT).0, 0.0);
    close(range("view entry").band(BOX, VIEWPORT).1, 0.25);
    close(range("view contain").band(BOX, VIEWPORT).0, 0.25);
    close(range("view contain").band(BOX, VIEWPORT).1, 0.75);
    close(range("view exit").band(BOX, VIEWPORT).0, 0.75);
    close(range("view exit").band(BOX, VIEWPORT).1, 1.0);
    close(range("view").band(BOX, VIEWPORT).0, 0.0);
    close(range("view").band(BOX, VIEWPORT).1, 1.0);
}

#[test]
fn a_percentage_is_a_fraction_of_its_own_phase() {
    // `entry` is a quarter of the crossing wide, so 40% into it is at 0.1.
    let partial = range("view entry 0% entry 40%");
    close(partial.band(BOX, VIEWPORT).1, 0.1);
    // And `cover 40%` is 40% of the whole crossing.
    close(range("view entry 0% cover 40%").band(BOX, VIEWPORT).1, 0.4);
}

#[test]
fn the_second_edge_is_the_end_so_a_bare_phase_means_its_own_end() {
    let band = range("view entry contain").band(BOX, VIEWPORT);
    close(band.0, 0.0);
    close(band.1, 0.75);
}

#[test]
fn a_band_written_backwards_is_the_same_interval() {
    let forwards = range("view entry 0% cover 40%").band(BOX, VIEWPORT);
    let backwards = range("view cover 40% entry 0%").band(BOX, VIEWPORT);
    close(backwards.0, forwards.0);
    close(backwards.1, forwards.1);
}

#[test]
fn a_box_taller_than_the_viewport_has_no_contain_phase() {
    // 600 px in a 300 px viewport: it is never entirely inside.
    let band = range("view contain").band(600.0, VIEWPORT);
    close(band.0, band.1);
    // The point it collapses to is where the box fills the viewport: `viewport / span`.
    close(band.0, VIEWPORT / (VIEWPORT + 600.0));
}

#[test]
fn the_fraction_moves_linearly_inside_the_band_and_holds_outside_it() {
    // `view entry 0% cover 40%`: the motion runs from crossing 0.0 to 0.4.
    let band = range("view entry 0% cover 40%");
    close(band.at(0.0, BOX, VIEWPORT), 0.0);
    close(band.at(0.1, BOX, VIEWPORT), 0.25);
    close(band.at(0.2, BOX, VIEWPORT), 0.5);
    close(band.at(0.4, BOX, VIEWPORT), 1.0);
    // Past the band the full pose holds; before it, the starting pose.
    close(band.at(0.9, BOX, VIEWPORT), 1.0);
    close(band.at(-0.5, BOX, VIEWPORT), 0.0);
}

#[test]
fn a_band_with_no_width_is_a_step_not_a_division() {
    let collapsed = range("view cover 40% cover 40%");
    close(collapsed.at(0.39, BOX, VIEWPORT), 0.0);
    close(collapsed.at(0.41, BOX, VIEWPORT), 1.0);
}

#[test]
fn the_default_range_is_the_whole_crossing() {
    assert_eq!(TimelineRange::default(), TimelineRange::new(Spec::default()));
}
