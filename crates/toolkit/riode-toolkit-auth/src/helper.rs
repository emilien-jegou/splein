// Responsibility: The helper's entry point — a single-threaded process that inherits the parent's
// socket and runs one PAM conversation.

use crate::pam_child::child_main;
use std::io::{BufReader, BufWriter};
use std::os::fd::{FromRawFd, RawFd};
use std::os::unix::net::UnixStream;

/// Runs one conversation on the stream inherited as `fd`, returning the exit code.
///
/// This exists so that the parent never calls `fork`. A forked child of a threaded
/// process inherits whatever locks the other threads held — the allocator's
/// included — and can deadlock before it runs a single instruction. Here the
/// child is a fresh process with exactly one thread, the descriptor arrives
/// already connected, and the conversation code itself is unchanged.
///
/// Public because the `riode-pam-helper` binary lives in this package as a second
/// target, which cannot reach `pub(crate)` items; hidden because it is plumbing
/// between two processes and never an application's entry point.
#[doc(hidden)]
pub fn run_helper(fd: RawFd, config_dir: &str, service: &str, user: &str) -> i32 {
    // SAFETY: the parent cleared close-on-exec on this descriptor and named it in
    // argv; this process has no other handle to it, so owning it here cannot
    // double-close.
    let stream = unsafe { UnixStream::from_raw_fd(fd) };
    let Ok(write_end) = stream.try_clone() else {
        tracing::error!(target: "riode::toolkit", "pam helper: cannot duplicate its socket");
        return 1;
    };
    let mut reader = BufReader::new(stream);
    let mut writer = BufWriter::new(write_end);
    child_main(config_dir, service, user, &mut reader, &mut writer);
    0
}
