// Responsibility: Proof of the baseline rule — the ascent and descent a group needs, and where each
// box in it starts — over the facts a line gathers, with no tree involved.

//! The adapter (`baseline.rs`) reads margins, padding and shaped content from the arena; the
//! arithmetic below it is what the three placement paths all reduce to, so it is tested as
//! arithmetic. A run of 24 px with four fifths of its box above the baseline and a run of 14 px share
//! one line, and the small one moves down by exactly the difference.
//!
//! The expectations are written as the same products the fixtures use, not as decimal literals: the
//! question here is the relationship between the numbers, and a rounded literal would pin float
//! dust instead of behaviour.

use super::*;

/// Equality within the dust a sum and a difference leave behind. The relationships below are exact
/// in algebra; in `f32` they are not, and pinning a rounding path is not what this file is for.
fn near(left: f32, right: f32) -> bool {
    (left - right).abs() < 1e-4
}

/// A single-line run of `size` px whose ascent is four fifths of its box.
fn run(size: f32) -> Contender {
    Contender {
        border: size,
        before: 0.0,
        after: 0.0,
        baseline: Some(size * 0.8),
    }
}

/// A box with no type at all: no baseline to publish.
fn blank(border: f32) -> Contender {
    Contender {
        border,
        before: 0.0,
        after: 0.0,
        baseline: None,
    }
}

#[test]
fn two_sizes_land_on_one_baseline() {
    let big = run(24.0);
    let small = run(14.0);
    let line = Line::of(&[small, big], None).expect("both runs publish a baseline");
    // The taller run sets the shared baseline; the deeper one sets how far the line hangs below it.
    assert_eq!(line.ascent, 24.0 * 0.8);
    assert_eq!(line.descent, 24.0 - 24.0 * 0.8);
    assert_eq!(line.extent(), 24.0, "the line is exactly the taller box");
    assert_eq!(line.offset(big), 0.0, "the taller run does not move");
    assert_eq!(
        line.offset(small),
        24.0 * 0.8 - 14.0 * 0.8,
        "the smaller run drops to meet the line"
    );
    // The whole point, in one assertion: both baselines are now one number.
    assert_eq!(
        line.offset(big) + 24.0 * 0.8,
        line.offset(small) + 14.0 * 0.8
    );
}

#[test]
fn a_margin_pushes_the_type_down_with_its_box() {
    let shifted = Contender {
        before: 10.0,
        ..run(14.0)
    };
    let line = Line::of(&[run(24.0), shifted], None).expect("both publish a baseline");
    assert_eq!(
        line.ascent,
        10.0 + 14.0 * 0.8,
        "the margin moved the baseline, so the line grew to hold it"
    );
    assert!(
        near(line.offset(shifted), 10.0),
        "and the box still starts after its own margin: {}",
        line.offset(shifted)
    );
}

#[test]
fn a_box_without_type_hangs_from_its_trailing_edge() {
    let text = run(24.0);
    let plain = blank(10.0);
    let line = Line::of(&[text, plain], None).expect("one publisher is a group");
    assert_eq!(
        line.offset(plain),
        24.0 * 0.8 - 10.0,
        "the box's bottom edge sits on the baseline"
    );
    assert!(near(line.offset(plain) + 10.0, line.ascent));
}

/// The fallback may place a box *above* the line's start: a box taller than the group hangs its top
/// past the baseline, and clamping that offset to zero would tear it off the line it was told to sit
/// on.
#[test]
fn a_tall_box_without_type_reaches_above_the_line() {
    let plain = blank(40.0);
    let line = Line::of(&[run(14.0), plain], None).expect("one publisher is a group");
    assert!(near(line.offset(plain), 14.0 * 0.8 - 40.0));
    assert!(
        near(line.offset(plain) + 40.0, line.ascent),
        "its bottom edge is still the baseline"
    );
}

#[test]
fn a_line_where_nothing_publishes_has_no_group() {
    assert_eq!(Line::of(&[blank(10.0), blank(20.0)], None), None);
    assert_eq!(Line::of(&[], None), None, "an empty line asked for nothing");
}

/// `baseline(last)` is the caller's choice of *which* number each box offers; the arithmetic is the
/// same, which is why a paragraph that wraps lines up on its final line by passing that one in.
#[test]
fn the_deeper_baseline_is_the_one_the_line_uses() {
    // A three-line paragraph: 12, 36 and 60 down from its content top.
    let paragraph = Contender {
        border: 72.0,
        before: 0.0,
        after: 0.0,
        baseline: Some(60.0),
    };
    let caption = run(14.0);
    let line = Line::of(&[paragraph, caption], None).expect("both publish a baseline");
    assert_eq!(line.ascent, 60.0, "the paragraph's last line leads");
    assert_eq!(
        line.offset(caption),
        60.0 - 14.0 * 0.8,
        "the one-line caption drops to the paragraph's last baseline"
    );
}
