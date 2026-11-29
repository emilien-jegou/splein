// Responsibility: Pins the single sizing policy the compile-time bakers share.

use maio_macro_support::{fit_within, MAX_TEXTURE_EDGE};

#[test]
fn natural_size_is_kept_when_nothing_is_asked_for() {
    assert_eq!(fit_within((320.0, 200.0), (None, None)), (320, 200));
}

#[test]
fn one_axis_derives_the_other_from_the_aspect_ratio() {
    assert_eq!(fit_within((400.0, 200.0), (Some(100.0), None)), (100, 50));
    assert_eq!(fit_within((400.0, 200.0), (None, Some(50.0))), (100, 50));
}

#[test]
fn both_axes_are_taken_verbatim() {
    assert_eq!(fit_within((400.0, 200.0), (Some(64.0), Some(64.0))), (64, 64));
}

#[test]
fn oversized_sources_are_clamped_on_their_longest_edge() {
    let (w, h) = fit_within((4096.0, 2048.0), (None, None));
    assert_eq!(w, MAX_TEXTURE_EDGE);
    assert_eq!(h, MAX_TEXTURE_EDGE / 2);
}

#[test]
fn degenerate_sources_still_produce_a_non_zero_texture() {
    assert_eq!(fit_within((0.0, 0.0), (None, None)), (1, 1));
    assert_eq!(fit_within((10.0, 10.0), (Some(0.0), Some(0.0))), (1, 1));
}
