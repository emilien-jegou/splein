// Responsibility: What one wait on the compositor's descriptor and the loop's own wake pipe decided.

//! Two descriptors, one wait.
//!
//! The loop blocks on the connection, and it has to stop blocking when a worker thread writes a
//! signal: the two arrive through different descriptors, and `poll` is the cheapest way to be asleep
//! for both. The third thing a wait can decide — nothing happened — is a deadline, which is how the
//! loop paces frames and idle work without a timer thread.
//!
//! Kept as a value rather than a `bool` because the four answers are four different instructions: a
//! lap with nothing to read, a lap a signal interrupted, and a connection the compositor has already
//! closed all look like "not readable" to a `bool`, and the last one must stop the loop.

use std::os::fd::{AsRawFd, BorrowedFd};
use std::time::Duration;

/// Which descriptor the wait woke for, or why it woke for neither.
pub(crate) enum Wake {
    /// The compositor has events: read and dispatch them.
    Connection,
    /// Something outside the loop asked for a pass. The pipe is drained by the caller.
    Signal,
    /// The deadline passed with nothing to do.
    Timeout,
    /// A signal interrupted the wait; lap again immediately.
    Interrupted,
    /// The connection cannot be used again. The loop must stop and say so.
    Failed(std::io::Error),
}

/// Waits for either descriptor, at most `timeout` — or forever when it is `None`.
///
/// The connection is preferred when both are ready: compositor events are the ones with a protocol
/// deadline attached, and the wake is drained on the next lap.
pub(crate) fn wait_on(
    connection: BorrowedFd<'_>,
    signal: BorrowedFd<'_>,
    timeout: Option<Duration>,
) -> Wake {
    let mut fds = [
        libc::pollfd {
            fd: connection.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
        libc::pollfd {
            fd: signal.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    // `poll` takes milliseconds as an `i32` and a negative value means "wait forever", so a deadline
    // longer than the protocol can express saturates rather than turning into an infinite one.
    let millis = match timeout {
        None => -1,
        Some(after) => i32::try_from(after.as_millis()).unwrap_or(i32::MAX),
    };
    // SAFETY: two valid `pollfd`s over descriptors that live for the whole call.
    let returned = unsafe { libc::poll(fds.as_mut_ptr(), 2, millis) };
    classify(returned, fds[0].revents, fds[1].revents)
}

/// Turn `poll`'s return value and both `revents` into the decision the loop needs.
fn classify(returned: libc::c_int, connection: libc::c_short, signal: libc::c_short) -> Wake {
    if returned < 0 {
        return from_error(std::io::Error::last_os_error());
    }
    if returned == 0 {
        return Wake::Timeout;
    }
    let terminal = libc::POLLERR | libc::POLLHUP | libc::POLLNVAL;
    if connection & terminal != 0 {
        return Wake::Failed(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            format!("the compositor closed the connection (revents {connection:#06x})"),
        ));
    }
    if connection & libc::POLLIN != 0 {
        return Wake::Connection;
    }
    if signal & libc::POLLIN != 0 {
        return Wake::Signal;
    }
    // The connection was readable without events and the socket said nothing this time: a lap with
    // no work, which is what a spurious wakeup looks like from here.
    Wake::Timeout
}

/// A wait that returned an error: an interrupted call is not a failure.
fn from_error(error: std::io::Error) -> Wake {
    if error.kind() == std::io::ErrorKind::Interrupted {
        Wake::Interrupted
    } else {
        Wake::Failed(error)
    }
}

#[cfg(test)]
mod poll_tests {
    use super::{classify, from_error, Wake};

    /// Nothing to read is a deadline, not a failure: the loop asked for a frame at that moment.
    #[test]
    fn a_timeout_is_a_deadline_not_a_failure() {
        assert!(matches!(classify(0, 0, 0), Wake::Timeout));
    }

    /// The connection wins when both are ready: its events carry the protocol's own deadlines.
    #[test]
    fn a_ready_connection_wins_over_a_ready_wake() {
        assert!(matches!(
            classify(2, libc::POLLIN, libc::POLLIN),
            Wake::Connection
        ));
        assert!(matches!(classify(1, 0, libc::POLLIN), Wake::Signal));
    }

    /// A hangup is terminal however much data it carries: the compositor is not coming back.
    #[test]
    fn a_hangup_is_terminal_however_much_data_it_carries() {
        for revents in [
            libc::POLLHUP,
            libc::POLLERR,
            libc::POLLNVAL,
            libc::POLLIN | libc::POLLHUP,
        ] {
            match classify(1, revents, 0) {
                Wake::Failed(error) => {
                    assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe, "{revents:#x}");
                }
                _ => panic!("revents {revents:#x} must stop the loop"),
            }
        }
    }

    /// An interrupted wait is not a broken connection.
    #[test]
    fn an_interrupted_wait_is_not_a_broken_connection() {
        let interrupted = std::io::Error::from_raw_os_error(libc::EINTR);
        assert!(matches!(from_error(interrupted), Wake::Interrupted));

        let bad_descriptor = std::io::Error::from_raw_os_error(libc::EBADF);
        assert!(matches!(from_error(bad_descriptor), Wake::Failed(_)));
    }
}
