// Responsibility: What one wait on the compositor's descriptor decided, and what the loop owes each answer.

use std::os::fd::{AsRawFd, BorrowedFd};
use std::time::Duration;

/// What one wait on the compositor's descriptor decided.
///
/// This used to be a `bool`, which collapsed three different facts into "not
/// readable": a lap with nothing to read, a lap a signal interrupted, and a
/// connection the compositor has already closed. The first two mean lap again;
/// the third means stop. Folded together, a dead connection looked exactly like a
/// quiet desktop and the loop spun on it until something else killed the process.
pub(crate) enum Readiness {
    /// The descriptor has data: read it and dispatch.
    Readable,
    /// The wait timed out; the desktop is quiet.
    Idle,
    /// A signal interrupted the wait; lap again immediately.
    Interrupted,
    /// The connection cannot be used again. The loop must stop and say so.
    Failed(std::io::Error),
}

/// Waits for the connection to become readable, at most `timeout`.
pub(crate) fn wait_readable(fd: BorrowedFd<'_>, timeout: Duration) -> Readiness {
    let mut poll_fd = libc::pollfd {
        fd: fd.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // `poll` takes milliseconds as an `i32` and treats a negative value as "wait forever", so a
    // wait longer than the protocol can express saturates rather than turning into an infinite one.
    let millis = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
    // SAFETY: one valid `pollfd` for one descriptor, which lives as long as the call.
    let returned = unsafe { libc::poll(&mut poll_fd, 1, millis) };
    classify(returned, poll_fd.revents)
}

/// Turn `poll`'s return value and `revents` into the decision the loop needs.
fn classify(returned: libc::c_int, revents: libc::c_short) -> Readiness {
    if returned < 0 {
        let error = std::io::Error::last_os_error();
        return from_error(error);
    }
    if returned == 0 {
        return Readiness::Idle;
    }
    let terminal = libc::POLLERR | libc::POLLHUP | libc::POLLNVAL;
    if revents & terminal != 0 {
        return Readiness::Failed(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            format!("the compositor closed the connection (revents {revents:#06x})"),
        ));
    }
    Readiness::Readable
}

/// A wait that returned an error: an interrupted call is not a failure.
fn from_error(error: std::io::Error) -> Readiness {
    if error.kind() == std::io::ErrorKind::Interrupted {
        Readiness::Interrupted
    } else {
        Readiness::Failed(error)
    }
}

#[cfg(test)]
mod poll_tests {
    use super::{classify, from_error, Readiness};

    #[test]
    fn a_timeout_is_idle_not_a_failure() {
        assert!(matches!(classify(0, 0), Readiness::Idle));
    }

    #[test]
    fn data_is_readable() {
        assert!(matches!(classify(1, libc::POLLIN), Readiness::Readable));
    }

    #[test]
    fn a_hangup_is_terminal_however_much_data_it_carries() {
        for revents in [
            libc::POLLHUP,
            libc::POLLERR,
            libc::POLLNVAL,
            libc::POLLIN | libc::POLLHUP,
        ] {
            match classify(1, revents) {
                Readiness::Failed(error) => {
                    assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe, "{revents:#x}");
                }
                _ => panic!("revents {revents:#x} must stop the loop"),
            }
        }
    }

    #[test]
    fn an_interrupted_wait_is_not_a_broken_connection() {
        let interrupted = std::io::Error::from_raw_os_error(libc::EINTR);
        assert!(matches!(from_error(interrupted), Readiness::Interrupted));

        let bad_descriptor = std::io::Error::from_raw_os_error(libc::EBADF);
        assert!(matches!(from_error(bad_descriptor), Readiness::Failed(_)));
    }
}
