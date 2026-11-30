//! Tests for the stopwatch's start/stop/reset state machine.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_common::{set_clock, ManualClock};

use crate::timed::use_stopwatch;

#[test]
fn reset_while_running_keeps_the_watch_usable() {
    let rt = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&rt);
    let clock = ManualClock::new(std::time::Instant::now());
    set_clock(&rt, clock.clone());
    let cx = Cx::new(Rc::clone(&rt));

    cx.enter_keyed("stopwatch", || {
        let watch = use_stopwatch();

        watch.start();
        clock.advance(Duration::from_secs(10));
        watch.stop();
        assert_eq!(watch.elapsed().get(), Duration::from_secs(10));
        assert!(!watch.running().get());

        // Reset a running watch: it keeps running, from zero.
        watch.start();
        clock.advance(Duration::from_secs(5));
        watch.reset();
        assert_eq!(watch.elapsed().get(), Duration::ZERO);
        assert!(watch.running().get());

        // It still measures, and `stop` still folds the post-reset run in.
        clock.advance(Duration::from_secs(3));
        watch.stop();
        assert_eq!(watch.elapsed().get(), Duration::from_secs(3));
        assert!(!watch.running().get());

        // A stopped watch resets to zero and stays stopped.
        watch.reset();
        assert_eq!(watch.elapsed().get(), Duration::ZERO);
        assert!(!watch.running().get());
    });
}
