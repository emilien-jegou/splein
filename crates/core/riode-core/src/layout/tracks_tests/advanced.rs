// Responsibility: Exercises track repetition, indefinite sizing, and distribution rules.

use super::*;

#[test]
fn fill_has_no_content_floor_and_a_fit_track_is_exactly_its_content() {
    // `fill` cannot be moved by an intrinsic: the review's `w=300` case, where the item overflows.
    assert_eq!(sizes("fill | fill", Some(300.0), 0.0), vec![150.0; 2]);
    // `fit` is the intrinsic and nothing else; the weighted sibling takes the rest.
    let resolved = resolve_with("fit | fill", Some(300.0), 0.0, &[80.0, 0.0]);
    assert_eq!(resolved.size(0), 80.0);
    assert_eq!(resolved.size(1), 220.0);
}

#[test]
fn a_clamp_can_floor_on_its_content() {
    // The floor is the content, the ceiling is the number: a track that grows to its ceiling and
    // hands the rest to its sibling.
    let roomy = resolve_with(
        "clamp(fit, fill, 200pt) | fill",
        Some(500.0),
        0.0,
        &[120.0, 0.0],
    );
    assert_eq!(roomy.size(0), 200.0);
    assert_eq!(roomy.size(1), 300.0);

    // Crushed below its content, the track holds its content and the container overflows.
    let tight = resolve_with(
        "clamp(fit, fill, 200pt) | fill",
        Some(100.0),
        0.0,
        &[120.0, 0.0],
    );
    assert_eq!(tight.size(0), 120.0);
    assert_eq!(tight.size(1), 0.0);
}

#[test]
fn a_repeat_expands_and_an_auto_repeat_counts_from_the_space() {
    assert_eq!(
        sizes("repeat(2, fill fill)", Some(400.0), 0.0),
        vec![100.0; 4]
    );
    // 1200 / 180 is six tracks, and six fixed tracks keep their 180 — the leftover 120 stays put,
    // because a fixed track states a size and does not take what is spare. `clamp(180pt, fill, 320pt)`
    // is the spelling that grows into it.
    assert_eq!(
        sizes("repeat(auto, 180pt)", Some(1200.0), 0.0),
        vec![180.0; 6]
    );
    let resolved = resolve_with("repeat(auto, 180pt)", Some(1200.0), 0.0, &[]);
    assert_eq!(end(&resolved), 1080.0);
}

#[test]
fn an_auto_repeat_counts_from_the_content_box_after_the_gap() {
    // (1200 + 12) / (180 + 12) = 6.3, so six tracks and five gaps inside the 1200.
    let resolved = resolve_with("repeat(auto, 180pt)", Some(1200.0), 12.0, &[]);
    assert_eq!(resolved.len(), 6);
    assert_eq!(resolved.size(0), 180.0);
    assert_eq!(end(&resolved), 1140.0);
}

#[test]
fn a_bounded_repeat_grows_into_the_space_it_was_counted_for() {
    // The count comes from the floor; the size comes from the ceiling.
    let resolved = resolve_with(
        "repeat(auto, clamp(180pt, fill, 320pt))",
        Some(1200.0),
        12.0,
        &[],
    );
    assert_eq!(resolved.len(), 6);
    assert_eq!(resolved.size(0), 190.0, "(1200 - 5 * 12) / 6");
    assert_eq!(end(&resolved), 1200.0);
}

#[test]
fn percentages_read_the_container_and_viewport_units_read_the_window() {
    assert_eq!(sizes("50% | fill", Some(400.0), 0.0), vec![200.0, 200.0]);
    // The window is 1000 wide and 800 tall in these tests.
    assert_eq!(sizes("20vw | fill", Some(600.0), 0.0), vec![200.0, 400.0]);
    assert_eq!(sizes("10vh | fill", Some(600.0), 0.0), vec![80.0, 520.0]);
}

/// An axis nobody bounded divides nothing: a weighted track reads its content, and the stack's total
/// is what it measured. This is what lets `rows=3` partition an auto-height column at all.
#[test]
fn an_indefinite_axis_resolves_a_weighted_track_to_its_content() {
    assert_eq!(sizes("fill | fill", None, 0.0), vec![0.0, 0.0]);
    let resolved = resolve_with("fill | fill", None, 0.0, &[40.0, 120.0]);
    assert_eq!(resolved.size(0), 40.0);
    assert_eq!(resolved.size(1), 120.0);
    assert_eq!(end(&resolved), 160.0);
    // A clamp holds its bounds there too.
    let resolved = resolve_with("clamp(100pt, fill, 150pt)", None, 0.0, &[20.0]);
    assert_eq!(
        resolved.size(0),
        100.0,
        "the floor is a statement, not a default"
    );
}

#[test]
fn a_declared_count_expands_without_any_space() {
    // The declared case is the one an indefinite axis can still answer.
    let expanded = list("3").expanded(None, 0.0);
    assert_eq!(expanded.len(), 3);
    let auto = TrackList::new(tracks("repeat(auto, 180pt)")).expanded(None, 0.0);
    assert_eq!(auto.len(), 1, "a derived count has no space to derive from");
}

#[test]
fn the_stack_can_be_distributed_inside_its_space() {
    let distribution = |mode: Distribution| {
        let expanded = TrackList::new(tracks("100pt | 100pt")).expanded(Some(400.0), 0.0);
        resolve(
            &expanded,
            TrackInput {
                window: (1000.0, 800.0),
                available: Some(400.0),
                gap: 8.0,
                intrinsic: Intrinsics::new(None, &[], None),
                distribution: mode,
            },
        )
    };
    let between = distribution(Distribution::SpaceBetween);
    assert_eq!(between.start(1), 300.0, "the free space becomes the gap");
    assert_eq!(end(&between), 400.0);

    let center = distribution(Distribution::Center);
    assert_eq!(center.start(0), 96.0, "(400 - 208) / 2");

    let flush_end = distribution(Distribution::End);
    assert_eq!(end(&flush_end), 400.0);
}

/// A `span` is subtraction between two edges, which is the whole reason the stack keeps cumulative
/// edges rather than sizes: two cells and the gap between them is one read.
#[test]
fn a_reach_across_tracks_is_two_edges_subtracted() {
    let resolved = resolve_with("3", Some(324.0), 12.0, &[]);
    assert_eq!(resolved.size(0), 100.0);
    assert_eq!(resolved.span(0, 2), 212.0);
    assert_eq!(end(&resolved), 324.0);
}

#[test]
fn an_empty_list_is_a_zero_stack_rather_than_a_panic() {
    let resolved = resolve(
        &[],
        TrackInput {
            window: (1000.0, 800.0),
            available: Some(300.0),
            gap: 8.0,
            intrinsic: Intrinsics::new(None, &[], None),
            distribution: Distribution::Start,
        },
    );
    assert_eq!(resolved.len(), 0);
    assert_eq!(end(&resolved), 0.0);
    assert_eq!(resolved.size(0), 0.0);
}

/// The division's own dust does not become a seam: six shares of a third of a pixel each may sum a
/// ten-thousandth short, and the stack still ends exactly on the container's edge.
#[test]
fn a_stack_ends_on_the_edge_it_was_given() {
    let resolved = resolve_with("6", Some(1141.0), 0.0, &[]);
    assert_eq!(
        end(&resolved),
        1141.0,
        "the stack's far edge is the container's"
    );
    let total: f32 = (0..resolved.len()).map(|track| resolved.size(track)).sum();
    assert_eq!(total, 1141.0, "and the sizes themselves add up");
}

/// The remainder rule cannot quietly fill space the bounds refused: a `clamp` ceiling that leaves half
/// the container unused leaves it unused, whatever the arithmetic says about the shares.
#[test]
fn an_unused_remainder_does_not_fill_a_ceiling() {
    let resolved = resolve_with("clamp(0pt, fill, 100pt)", Some(1141.0), 0.0, &[]);
    assert_eq!(resolved.size(0), 100.0, "the ceiling is the ceiling");
    assert_eq!(
        end(&resolved),
        100.0,
        "and the space it refused is still free"
    );
}

/// Two identical passes are the same stack, to the float — the property `purity_tests` asks of the
/// whole pass, asked here of the division that feeds it.
#[test]
fn two_identical_resolves_are_the_same_stack() {
    let first = resolve_with("6", Some(1141.0), 0.0, &[]);
    let second = resolve_with("6", Some(1141.0), 0.0, &[]);
    assert_eq!(end(&first), end(&second));
    for track in 0..first.len() {
        assert_eq!(first.size(track), second.size(track));
        assert_eq!(first.start(track), second.start(track));
    }
}
