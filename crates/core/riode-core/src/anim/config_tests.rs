// Single responsibility: Tests for the engine-wide motion configuration flag.

#[test]
fn the_flag_defaults_off_and_round_trips() {
    assert!(!super::skip_animations());
    super::set_skip_animations(true);
    assert!(super::skip_animations());
    super::set_skip_animations(false);
    assert!(!super::skip_animations());
}
