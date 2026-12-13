// Responsibility: Proof that a host other than winit drives the loop — two surfaces opened, one resized, one gone.

use std::sync::atomic::Ordering;

use super::fake_host::{Fixture, Step};
use super::fake_host_records::frames_on;
use super::imports::*;

/// Runs a two-window app on the fake host, with nothing native behind it.
#[test]
fn a_second_host_drives_the_loop_without_a_window() {
    let (fixture, host) = Fixture::new(
        &[
            ("main", WindowOptions::new("Main", 800, 600)),
            ("settings", WindowOptions::new("Settings", 480, 360)),
        ],
        vec![
            Step::Ready,
            Step::Show("settings"),
            Step::AboutToWait,
            Step::Wake,
            Step::Resize(0),
            Step::Resize(1),
            Step::Draw(0),
            Step::Draw(1),
            Step::Type(0),
            Step::AboutToWait,
            Step::Gone(0),
            Step::Gone(1),
        ],
    );
    fixture.run(host);

    let windows = std::rc::Rc::clone(&fixture.windows);
    let exited = &fixture.records.exited;
    let woke = std::sync::Arc::clone(&fixture.records.woke);
    let opened = fixture.records.opened.borrow().clone();
    assert_eq!(opened.len(), 2, "main, and the one a view asked for");
    assert_ne!(opened[0], opened[1], "each window routes by its own surface");
    assert!(windows.decl(WindowId::MAIN).is_some(), "the host did not own the set");
    assert!(
        opened.iter().any(|surface| frames_on(*surface) > 0),
        "a frame was presented"
    );
    assert!(
        !fixture.records.slept.borrow().is_empty(),
        "the quiet moment asked when to wake"
    );
    // The handle the loop took from the host is the one a worker would keep: calling it has to reach
    // the host's own channel, or a signal written off the loop thread would never draw.
    let waker = fixture
        .records
        .handed
        .borrow()
        .clone()
        .expect("the loop asked for a wake handle");
    waker.wake();
    assert_eq!(
        woke.load(Ordering::Relaxed),
        1,
        "a wake reached the host through the handle the loop handed out"
    );
    assert!(
        exited.load(Ordering::Relaxed),
        "the last close ends the loop through the host"
    );
    assert!(
        windows.open_keys().is_empty(),
        "every window it opened is recorded as closed"
    );
}
