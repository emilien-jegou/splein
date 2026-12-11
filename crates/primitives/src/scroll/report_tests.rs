// Responsibility: Proof that one reporter carries both channels, and that it fires only on a change.

use super::*;
use std::cell::RefCell;
use std::rc::Rc;

fn reporter() -> (Rc<RefCell<Vec<ScrollOffsets>>>, ScrollReport) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    let report = ScrollReport::new(Some(OnScroll::from(move |offsets: ScrollOffsets| {
        sink.borrow_mut().push(offsets);
    })));
    (seen, report)
}

#[test]
fn the_callback_carries_both_offsets() {
    let (seen, report) = reporter();
    report.note(true, 40.0);
    report.note(false, 90.0);
    assert_eq!(
        *seen.borrow(),
        vec![
            ScrollOffsets { x: 40.0, y: 0.0 },
            ScrollOffsets { x: 40.0, y: 90.0 }
        ],
        "each call carries the pair as it stood at that note"
    );
}

#[test]
fn a_repeat_of_the_same_offset_is_not_an_event() {
    let (seen, report) = reporter();
    report.note(false, 10.0);
    report.note(false, 10.0);
    assert_eq!(seen.borrow().len(), 1, "an unmoved axis is not a scroll event");
}

#[test]
fn a_disabled_channel_never_reports() {
    let (seen, report) = reporter();
    report.note(false, 25.0);
    assert_eq!(seen.borrow().last().map(|o| o.x), Some(0.0));
}
