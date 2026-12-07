// Single responsibility: Tests for the engine-wide motion configuration flag — its default, its
// round trip, and the thread that owns it.

#[test]
fn the_flag_defaults_off_and_round_trips() {
    assert!(!super::skip_animations());
    super::set_skip_animations(true);
    assert!(super::skip_animations());
    super::set_skip_animations(false);
    assert!(!super::skip_animations());
}

/// The flag is per-thread, and that is the whole point: a test binary runs its tests on parallel
/// threads, so a process-global flag let one test's setup silence another test's animation. A
/// thread that never set it reads off, whatever a neighbour did.
#[test]
fn a_neighbour_thread_never_sees_this_threads_test_mode() {
    super::set_skip_animations(true);
    let seen = std::thread::spawn(super::skip_animations)
        .join()
        .expect("the probe thread ran");
    super::set_skip_animations(false);
    assert!(!seen, "test mode is this thread's, not the process's");
}

/// `instant` is the scoped twin and stays additive: inside its body the answer is yes whatever
/// the flag says, and on the way out the flag is the answer again.
#[test]
fn instant_is_a_scope_over_the_flag_and_restores_it() {
    super::set_skip_animations(false);
    assert!(super::instant(super::skip_animations), "inside the scope");
    assert!(!super::skip_animations(), "and outside it again");

    super::set_skip_animations(true);
    assert!(super::instant(super::skip_animations), "the flag still holds");
    assert!(super::skip_animations(), "and survives the scope's exit");
    super::set_skip_animations(false);
}
