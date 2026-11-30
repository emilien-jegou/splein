// Responsibility: Drives the util hooks headlessly — containers, memory across a build, clock time.

// No engine: a runtime, ambient scope and one entry body, so the hooks run in the
// same plumbing a component body does. `cargo run -p riode-toolkit-util --example containers`

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_common::{set_clock, ManualClock};
use riode_toolkit_util::{
    use_counter, use_derived, use_list, use_map, use_previous, use_stopwatch, use_toggle,
};

fn main() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);

    // Time is injected, not read: the stopwatch measures exactly what this
    // example says elapsed, with no sleep anywhere.
    let manual = ManualClock::new(Instant::now());
    set_clock(&runtime, manual.clone());
    let cx = Cx::new(Rc::clone(&runtime));

    // The same body twice, under the same key: the second build is the one where
    // `use_previous` and the recalled signals have something to report.
    for build in 0..2 {
        cx.enter_keyed("demo", || {
            let enabled = use_toggle(false);
            let count = use_counter(0);
            let names = use_list::<String>();
            let by_id = use_map::<u32, String>();
            let watch = use_stopwatch();
            let doubled = use_derived(move || count.get() * 2);
            let previous = use_previous(&count.signal());

            if build == 0 {
                enabled.set(true);
                count.add(2);
                names.push("alpha".to_string());
                names.push("beta".to_string());
                names.push("gamma".to_string());
                names.move_item(0, 2);
                by_id.insert(1, "one".to_string());
                by_id.insert(2, "two".to_string());
                by_id.remove(&1);
                watch.start();
                println!("build 0: counter={} list={:?}", count.get(), names.get());
            } else {
                // The signals were recalled, so the state set on build 0 is here.
                watch.stop();
                println!(
                    "build 1: enabled={} counter={} doubled={} previous={:?}",
                    enabled.get(),
                    count.get(),
                    doubled.get(),
                    previous
                );
                println!(
                    "build 1: list={:?} map={:?} elapsed={:?}",
                    names.get(),
                    by_id.get(),
                    watch.elapsed().get()
                );
                assert!(enabled.get(), "toggle state must survive a rebuild");
                assert_eq!(previous, Some(0), "previous is what the last build saw");
                assert_eq!(names.get(), vec!["beta", "gamma", "alpha"]);
                assert_eq!(by_id.len(), 1);
            }
        });
        manual.advance(Duration::from_millis(1500));
    }

    println!("ok");
}
