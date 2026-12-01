// Responsibility: The PAM helper child's fork plumbing — spawn, pump, and reclaim.

use crate::wire::{read_event, PamEvent, PamResult};
use riode_toolkit_common::BridgeSender;
use std::io::{BufReader, BufWriter};
use std::os::unix::net::UnixStream;

pub(super) struct ChildHandle {
    pub(super) pid: libc::pid_t,
    pub(super) _writer: BufWriter<UnixStream>,
}

impl Clone for ChildHandle {
    fn clone(&self) -> Self {
        // The clone shares nothing but the pid: the writer is one-directional
        // plumbing, and a cloned conversation must not double-write into the
        // child. try_clone keeps the fd alive for the type's shape.
        let writer = self._writer.get_ref().try_clone().ok();
        Self {
            pid: self.pid,
            _writer: writer.map(BufWriter::new).unwrap_or_else(|| {
                BufWriter::new(dead_stream())
            }),
        }
    }
}

/// A stream whose peer is already gone: writes fail instead of losing the
/// response (used when the real writer cannot be cloned).
fn dead_stream() -> UnixStream {
    let (dead, _live) = UnixStream::pair().expect("socketpair");
    dead
}

impl Drop for ChildHandle {
    fn drop(&mut self) {
        // SAFETY: kill(2) on a pid from our own fork; the helper must die —
        // its writer is going away, so the conversation cannot continue.
        unsafe { libc::kill(self.pid, libc::SIGKILL) };
        // SAFETY: the same pid; the blocking reclamation collects the freshly
        // killed child (a failed ECHILD pass falls through to the probe).
        let reaped = unsafe { libc::waitpid(self.pid, std::ptr::null_mut(), 0) };
        if reaped < 0 {
            // SAFETY: same pid; clears a helper that already exited on its
            // own (ECHILD is harmless there).
            unsafe { libc::waitpid(self.pid, std::ptr::null_mut(), libc::WNOHANG) };
        }
    }
}

/// Reaps the child if it has exited; never blocks. A child that just sent
/// its final `Exit` event is gone by the time we look, so this clears the
/// zombie; the `Ok(0)` (still running) case is left to `abort`/drop.
pub(super) fn reap_if_exited(pid: libc::pid_t) {
    // SAFETY: waitpid on a pid from our own fork, non-blocking.
    unsafe {
        libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG);
    }
}


/// The fork plumbing: the child either runs the real libpam conversation
/// (dlopen at runtime) or the scripted stub when `RIODE_PAM_STUB` is set
/// (hermetic tests).
pub(super) struct ChildPair {
    pub(super) pid: libc::pid_t,
    pub(super) reader: BufReader<UnixStream>,
    pub(super) stream: UnixStream,
}

pub(super) fn spawn_child(config_dir: &str, config: &str, user: &str) -> Option<ChildPair> {
    let (to_child, child_in) = UnixStream::pair().ok()?;
    let (parent_in, from_child) = UnixStream::pair().ok()?;
    // SAFETY: fork(2). The child only touches the pipe fds and pre-fork data.
    let pid = unsafe { libc::fork() };
    match pid {
        -1 => None,
        0 => {
            drop(to_child);
            drop(parent_in);
            let mut reader = BufReader::new(child_in);
            let mut writer = BufWriter::new(from_child);
            crate::pam_child::child_main(config_dir, config, user, &mut reader, &mut writer);
            std::process::exit(0);
        }
        pid => {
            drop(child_in);
            drop(from_child);
            let reader = BufReader::new(parent_in);
            let stream = to_child;
            Some(ChildPair {
                pid,
                reader,
                stream,
            })
        }
    }
}

pub(super) fn pump_child(mut reader: BufReader<UnixStream>, sender: BridgeSender<PamEvent>) {
    loop {
        match read_event(&mut reader) {
            Ok(event @ PamEvent::Exit(_)) => {
                sender.emit(event);
                return;
            }
            Ok(event) => sender.emit(event),
            Err(error) => {
                tracing::debug!(target: "riode::toolkit", "pam pipe: {error}");
                sender.emit(PamEvent::Exit(PamResult::PamError));
                return;
            }
        }
    }
}

