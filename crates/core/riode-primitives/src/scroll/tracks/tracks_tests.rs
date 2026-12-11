// Responsibility: Proves the track arithmetic — sizes, starts, the inverse, and the edit replay.

use super::*;

const EPS: f64 = 1e-9;

fn assert_near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < EPS,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn uniform_axis_multiplies_and_divides() {
    let tracks = ScrollTrack::uniform(32.0);
    assert_near(tracks.size(7) as f64, 32.0);
    assert_near(tracks.start(7), 224.0);
    assert_near(tracks.total(10), 320.0);
    assert_eq!(tracks.index_at(0.0), 0);
    assert_eq!(tracks.index_at(31.9), 0);
    assert_eq!(tracks.index_at(32.0), 1);
    assert_eq!(tracks.index_at(1_000.0), 31);
}

#[test]
fn an_override_moves_every_start_above_it_and_none_below() {
    let tracks = ScrollTrack::uniform(32.0).with(1, 100.0);
    assert_near(tracks.start(0), 0.0);
    assert_near(tracks.start(1), 32.0);
    assert_near(tracks.start(2), 132.0);
    assert_near(tracks.start(3), 164.0);
    assert_near(tracks.total(3), 164.0);
    assert_eq!(tracks.index_at(131.9), 1);
    assert_eq!(tracks.index_at(132.0), 2);
}

#[test]
fn index_at_skips_a_hidden_track_forward() {
    let tracks = ScrollTrack::uniform(32.0).with(0, 100.0);
    tracks.hide(1);
    assert_near(tracks.size(1) as f64, 0.0);
    assert_near(tracks.start(1), 100.0);
    assert_near(tracks.start(2), 100.0);
    assert_near(tracks.start(3), 132.0);
    // Pixel 100 belongs to the first track that actually paints it, not the hidden one.
    assert_eq!(tracks.index_at(100.0), 2);
    assert_eq!(tracks.index_at(99.9), 0);
}

#[test]
fn hide_then_show_restores_the_size_and_costs_no_override() {
    let tracks = ScrollTrack::uniform(32.0).with(2, 240.0);
    tracks.hide(2);
    assert_near(tracks.size(2) as f64, 0.0);
    tracks.show(2);
    assert_near(tracks.size(2) as f64, 240.0);
    assert_near(tracks.start(3), 240.0 + 32.0 * 2.0);
    // Showing a track that was never hidden is a no-op, not a panic.
    tracks.show(9);
    assert_near(tracks.size(9) as f64, 32.0);
}

#[test]
fn insert_shifts_overrides_up_and_new_tracks_take_the_default() {
    let tracks = ScrollTrack::uniform(32.0).with(1, 100.0);
    tracks.insert(0, 2);
    assert_near(tracks.size(0) as f64, 32.0);
    assert_near(tracks.size(1) as f64, 32.0);
    assert_near(tracks.size(3) as f64, 100.0);
    assert_near(tracks.start(3), 96.0);
    assert_eq!(tracks.remap(1), Some(3));
    assert_eq!(tracks.remap(0), Some(2));
}

#[test]
fn remove_drops_the_gap_and_reports_the_indices_it_destroyed() {
    let tracks = ScrollTrack::uniform(32.0).with(4, 100.0);
    tracks.remove(3, 1);
    assert_eq!(tracks.remap(2), Some(2));
    assert_eq!(tracks.remap(3), None);
    assert_eq!(tracks.remap(4), Some(3));
    assert_eq!(tracks.remap(5), Some(4));
    // The override that sat at 4 is now at 3.
    assert_near(tracks.size(3) as f64, 100.0);
}

#[test]
fn remap_replays_the_whole_log_in_order() {
    let tracks = ScrollTrack::uniform(24.0);
    tracks.insert(0, 10);
    tracks.remove(4, 2);
    tracks.insert(7, 1);
    // 12 → +10 = 22 → above the removed gap, so −2 = 20 → +1 (20 ≥ 7) = 21.
    assert_eq!(tracks.remap(12), Some(21));
    // 3 → +10 = 13 → −2 = 11 → +1 = 12.
    assert_eq!(tracks.remap(3), Some(12));
    assert_eq!(tracks.pending_edits().len(), 3);
}

#[test]
fn draining_the_log_clears_the_remap() {
    let tracks = ScrollTrack::uniform(24.0);
    tracks.insert(0, 5);
    let drained = tracks.drain_edits();
    assert_eq!(drained.len(), 1);
    assert!(tracks.pending_edits().is_empty());
    assert_eq!(tracks.remap(3), Some(3));
}

#[test]
fn from_dense_spells_every_track_and_prunes_the_default() {
    let tracks = ScrollTrack::from_dense(vec![56.0, 240.0, 240.0, 96.0]);
    assert_near(tracks.size(0) as f64, 56.0);
    assert_near(tracks.size(3) as f64, 96.0);
    assert_near(tracks.total(4), 632.0);
    // Track 0 became the default by construction, so it costs no override: k = 3, not 4.
    assert_near(tracks.start(2), 296.0);
    assert_eq!(tracks.index_at(295.0), 1);
    assert_eq!(tracks.index_at(296.0), 2);
}

#[test]
fn an_all_hidden_axis_has_no_inverse() {
    let tracks = ScrollTrack::uniform(0.0);
    assert_near(tracks.size(3) as f64, 0.0);
    assert_eq!(tracks.index_at(1_000.0), 0);
}

#[test]
fn a_static_axis_reports_no_epoch() {
    let tracks = ScrollTrack::uniform(32.0);
    assert!(tracks.epoch().is_none());
    tracks.set(0, 64.0);
    assert!(tracks.epoch().is_none());
}

#[test]
fn large_indices_stay_exact() {
    // The sheet this exists for: a million rows of 24 px is 2.4e7 px, where f32 has already lost
    // sub-pixel resolution but f64 has not.
    let tracks = ScrollTrack::uniform(24.0).with(999_999, 88.0);
    let px = tracks.start(999_999);
    assert_near(px, 999_999.0 * 24.0);
    assert_eq!(tracks.index_at(px), 999_999);
    assert_eq!(tracks.index_at(px - 0.5), 999_998);
}
