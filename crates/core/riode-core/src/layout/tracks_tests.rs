// Responsibility: The track resolve's table — the review's own numbers, the bound loop, and the
// rules an indefinite axis follows.

use super::super::intrinsics::Intrinsics;
use super::*;

fn tracks(input: &str) -> Vec<Track> {
    riode_grammar::track::parse(input).expect("parses")
}

/// The list a written value states, through the door its shape names: a bare count is the *literal*
/// door (`cols=3`, `TrackList::from(u32)`) and anything else is the *expression* door
/// (`cols="200pt | fill"`). One number, two shapes, and this helper is the seam between them.
fn list(input: &str) -> TrackList {
    match input.parse::<u32>() {
        Ok(count) => TrackList::from(count),
        Err(_) => TrackList::new(tracks(input)),
    }
}

/// Resolves a written list against an available extent, with every `fit` track reading `intrinsic`.
fn resolve_with(input: &str, available: Option<f32>, gap: f32, intrinsic: &[f32]) -> Resolved {
    let expanded = list(input).expanded(available, gap);
    resolve(
        &expanded,
        TrackInput {
            window: (1000.0, 800.0),
            available,
            gap,
            intrinsic: Intrinsics::new(None, intrinsic, None),
            distribution: Distribution::Start,
        },
    )
}

/// The far edge of the last track: where the stack stops inside its container.
fn end(resolved: &Resolved) -> f32 {
    resolved.start(resolved.len())
}

/// Every track's size, rounded, so an assertion reads as the number an author predicts.
fn sizes_of(resolved: &Resolved) -> Vec<f32> {
    (0..resolved.len())
        .map(|track| (resolved.size(track) * 1000.0).round() / 1000.0)
        .collect()
}

fn sizes(input: &str, available: Option<f32>, gap: f32) -> Vec<f32> {
    sizes_of(&resolve_with(input, available, gap, &[]))
}

fn sizes2(input: &str, available: f32) -> Vec<f32> {
    sizes(input, Some(available), 0.0)
}

#[test]
fn a_count_divides_the_space_evenly() {
    assert_eq!(sizes("3", Some(300.0), 0.0), vec![100.0; 3]);
}

#[test]
fn weighted_tracks_split_by_their_weights() {
    assert_eq!(
        sizes("fill | fill(2) | fill", Some(400.0), 0.0),
        vec![100.0, 200.0, 100.0]
    );
}

#[test]
fn a_fixed_track_takes_its_size_and_the_rest_is_shared() {
    assert_eq!(sizes("200pt | fill", Some(500.0), 0.0), vec![200.0, 300.0]);
}

/// A bound is a number before anything is allocated, so it behaves like the length it resolves to —
/// and the percentage side re-reads the axis on every pass, which is the whole reason it exists.
#[test]
fn a_bound_resolves_to_one_of_its_two_lengths() {
    // 25% of 2000 is 500, so the 280 side wins; of 800 it is 200, so the percentage wins.
    assert_eq!(
        sizes("min(25%, 280pt) | fill", Some(2000.0), 0.0),
        vec![280.0, 1720.0]
    );
    assert_eq!(
        sizes("min(25%, 280pt) | fill", Some(800.0), 0.0),
        vec![200.0, 600.0]
    );
    // `max` is the mirror: a 200 px floor that gives way on a wide axis.
    assert_eq!(
        sizes("max(200pt, 30%) | fill", Some(500.0), 0.0),
        vec![200.0, 300.0]
    );
    assert_eq!(
        sizes("max(200pt, 30%) | fill", Some(1000.0), 0.0),
        vec![300.0, 700.0]
    );
}

/// A bound is not weighted: it takes its number and the weighted tracks divide what is left, exactly
/// as a plain length would.
#[test]
fn a_bound_does_not_compete_for_the_remaining_space() {
    assert_eq!(
        sizes("min(100pt, 25%) | fill | fill", Some(600.0), 0.0),
        vec![100.0, 250.0, 250.0]
    );
}

#[test]
fn the_gap_is_taken_out_before_the_space_is_divided() {
    // 300 - 2 * 12 = 276, split three ways.
    assert_eq!(sizes("3", Some(300.0), 12.0), vec![92.0; 3]);
    let resolved = resolve_with("3", Some(300.0), 12.0, &[]);
    assert_eq!(resolved.size(0), 92.0);
    assert_eq!(resolved.start(1), 104.0, "a track starts after the gap");
    assert_eq!(end(&resolved), 300.0);
}

/// The review's two widths: a bounded track stops growing and the remainder goes to the tracks that
/// can still move. This is the whole of the bounded-allocation contract.
#[test]
fn a_ceiling_stops_a_track_and_the_remainder_is_redistributed() {
    assert_eq!(
        sizes(
            "clamp(100pt, fill, 150pt) | fill(2) | fill",
            Some(600.0),
            0.0
        ),
        vec![150.0, 300.0, 150.0]
    );
    assert_eq!(
        sizes(
            "clamp(100pt, fill, 150pt) | fill(2) | fill",
            Some(900.0),
            0.0
        ),
        vec![150.0, 500.0, 250.0]
    );
}

#[test]
fn a_floor_holds_and_the_overflow_is_stated_rather_than_hidden() {
    // The floor is above the share, so the track takes the floor and the container overflows.
    let sizes = sizes("clamp(180pt, fill, 320pt) | fill", Some(300.0), 0.0);
    assert_eq!(sizes, vec![180.0, 120.0]);
    // Narrower than its own floor: the track still states the floor.
    assert_eq!(
        sizes2("clamp(180pt, fill, 320pt) | fill", 100.0),
        vec![180.0, 0.0]
    );
}

#[path = "tracks_tests/advanced.rs"]
mod advanced;
