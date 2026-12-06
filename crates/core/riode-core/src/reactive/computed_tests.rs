// Responsibility: `Computed::once` coverage — the latch is monotone under
// re-evaluation, and a reader only ever leaves `false` behind.

use std::cell::RefCell;
use std::rc::Rc;

use super::ambient_guard;
use super::signal::Signal;
use super::*;

#[test]
fn once_latches_the_first_truth_and_never_unlatches() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let progress = Signal::new(Rc::clone(&runtime), 0.1f32);
    let shown = progress.map(|v| v >= 0.3).once();

    assert!(!shown.get(), "not yet in view");
    progress.set(0.4);
    assert!(shown.get(), "crossing the threshold reveals");
    progress.set(0.1);
    assert!(shown.get(), "scrolling back must not un-reveal");
}

#[test]
fn once_reads_true_at_once_when_the_source_already_qualifies() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let progress = Signal::new(Rc::clone(&runtime), 0.8f32);
    let shown = progress.map(|v| v >= 0.3).once();

    assert!(shown.get(), "a mount that is already in view starts revealed");
    assert!(shown.get(), "a second read is the same answer, not a re-latch");
}
