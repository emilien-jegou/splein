// Responsibility: Tests for the `from=` + `timeline=` pair — what it lowers to, and what it refuses.

use super::resolve;

#[test]
fn the_paired_attributes_lower_to_one_timeline() {
    let timeline = resolve(
        Some("opacity 0 y 24".to_string()),
        Some("view entry 0% cover 40%".to_string()),
    )
    .expect("the pair is a declaration");
    assert_eq!(timeline.from.opacity, Some(0.0));
    assert_eq!(timeline.from.y, Some(24.0));
    assert_eq!(timeline.from.x, None);
    // The band's far edge is 40% of the whole crossing, so the motion is already complete at 0.4.
    assert_eq!(timeline.range.at(0.4, 100.0, 300.0), 1.0);
    assert_eq!(timeline.range.at(0.2, 100.0, 300.0), 0.5);
}

#[test]
fn a_pose_with_no_band_is_dropped() {
    assert!(resolve(Some("opacity 0".to_string()), None).is_none());
}

#[test]
fn a_band_with_no_pose_is_dropped() {
    assert!(resolve(None, Some("view entry".to_string())).is_none());
}

#[test]
fn nothing_written_is_nothing_declared() {
    assert!(resolve(None, None).is_none());
}

#[test]
fn a_band_the_grammar_refuses_drops_the_pair() {
    // The macro refuses this at the literal; a hand-built element must not animate something the
    // author did not ask for.
    assert!(resolve(
        Some("opacity 0".to_string()),
        Some("view middle".to_string())
    )
    .is_none());
}

#[test]
fn the_pose_reads_the_phase_grammar_so_a_typo_drops_it() {
    assert!(resolve(
        Some("opacity oops".to_string()),
        Some("view entry".to_string())
    )
    .is_none());
}
