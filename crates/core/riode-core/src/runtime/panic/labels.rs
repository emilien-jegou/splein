// Responsibility: The boundary frame stack — the label chain a report names, and the capture of
// the panic unwinding through the innermost frame.

use super::capture::Capture;
use std::cell::{Cell, RefCell};

/// One boundary running on this thread, and the panic it is about to catch.
struct Entry {
    /// What the report calls the code that was running.
    label: &'static str,
    /// The panic offered by the hook. Only the innermost frame ever holds one,
    /// because the hook runs before unwinding begins and the boundary that stops
    /// that unwinding is the frame that was innermost at that moment.
    capture: Cell<Option<Capture>>,
}

thread_local! {
    /// Labels of the boundaries running on this thread, outermost first.
    static STACK: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
}

/// Pops its label when dropped, so unwinding cannot leave a stale label behind.
pub(super) struct Frame;

impl Drop for Frame {
    fn drop(&mut self) {
        let swallowed = STACK.with(|stack| {
            stack
                .borrow_mut()
                .pop()
                .and_then(|entry| entry.capture.take())
        });
        // A frame that still holds a capture is a panic nobody filed: the body
        // caught it itself with its own `catch_unwind`, so the boundary saw a
        // clean run and the failure left no incident. Say so once — silence is
        // the one thing a swallowed panic must not be.
        if swallowed.is_some() {
            super::hook::warn_swallowed();
        }
    }
}

/// Pushes a boundary label for the guard's lifetime.
pub(super) fn enter(label: &'static str) -> Frame {
    STACK.with(|stack| {
        stack.borrow_mut().push(Entry {
            label,
            capture: Cell::new(None),
        });
    });
    Frame
}

/// Offers a panic's capture to the innermost boundary running on this thread.
///
/// `false` when no boundary is running: the panic will not be caught, so nothing
/// holds it and the caller is the one that has to announce it.
pub(super) fn offer(capture: Capture) -> bool {
    STACK.with(|stack| match stack.borrow().last() {
        Some(entry) => {
            entry.capture.set(Some(capture));
            true
        }
        None => false,
    })
}

/// Takes the capture for the panic the innermost boundary just caught.
///
/// Reads the innermost frame because that is the frame that stopped the unwinding
/// — the deeper ones have already popped on the way out.
pub(super) fn take_capture() -> Option<Capture> {
    STACK.with(|stack| {
        stack
            .borrow()
            .last()
            .and_then(|entry| entry.capture.take())
    })
}

/// The running chain, outermost first — `frame > present > scene_pass`.
///
/// Reads the stack at the moment it is called, so a boundary calls it *before*
/// its guard drops: that is what puts its own label in the chain.
pub(super) fn describe() -> String {
    STACK.with(|stack| {
        let stack = stack.borrow();
        if stack.is_empty() {
            return "-".to_string();
        }
        let mut chain = String::new();
        for entry in stack.iter() {
            if !chain.is_empty() {
                chain.push_str(" > ");
            }
            chain.push_str(entry.label);
        }
        chain
    })
}

/// Whether any boundary is running on this thread.
pub(super) fn active() -> bool {
    STACK.with(|stack| !stack.borrow().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guard_pops_its_label_even_while_unwinding() {
        let outer = enter("outer");
        assert_eq!(describe(), "outer");
        {
            let _inner = enter("inner");
            assert_eq!(describe(), "outer > inner");
        }
        assert_eq!(describe(), "outer");
        drop(outer);
        assert_eq!(describe(), "-");
        assert!(!active());
    }

    #[test]
    fn unwinding_pops_the_labels_it_crossed() {
        let _outer = enter("outer");
        let caught = std::panic::catch_unwind(|| {
            let _inner = enter("inner");
            panic!("boom");
        });
        assert!(caught.is_err());
        assert_eq!(describe(), "outer");
    }

    #[test]
    fn a_capture_lands_in_the_innermost_frame_and_is_taken_once() {
        assert!(!offer(Capture::new("nowhere:1:1".to_string(), "main".to_string())));
        let _outer = enter("outer");
        let _inner = enter("inner");
        assert!(offer(Capture::new("src/x.rs:2:3".to_string(), "main".to_string())));
        // The inner frame is the one that will catch, so it is the one that holds it.
        assert!(take_capture().is_some());
        assert!(take_capture().is_none(), "a capture is taken exactly once");
    }
}
