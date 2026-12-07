// Responsibility: The PAM helper's process plumbing — find it, spawn it with the socket, pump, and
// reclaim.

use crate::wire::{Frames, PamEvent, PamResult};
use riode_toolkit_common::BridgeSender;
use std::io::{BufReader, BufWriter};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

/// One live helper process: its pid and the socket it talks on.
///
/// Deliberately **not** `Clone`. The pid is the conversation's whole identity —
/// `Drop` kills it and reaps it — so a second handle to the same pid would let
/// one owner `abort()` the other's live login. Every caller that needs to share
/// one already holds `Rc<RefCell<Option<ChildHandle>>>`, which is the only way to
/// reach it (and the way `Pam` does: at most one live head, enforced by the cell).
pub(super) struct ChildHandle {
    pub(super) pid: libc::pid_t,
    pub(super) _writer: BufWriter<UnixStream>,
}

impl Drop for ChildHandle {
    fn drop(&mut self) {
        // SAFETY: kill(2) on the helper's pid, which we spawned and own; it must die —
        // its writer is going away, so the conversation cannot continue.
        unsafe { libc::kill(self.pid, libc::SIGKILL) };
        // SAFETY: the same pid; the blocking reclamation collects the freshly
        // killed helper (a failed ECHILD pass falls through to the probe).
        let reaped = unsafe { libc::waitpid(self.pid, std::ptr::null_mut(), 0) };
        if reaped < 0 {
            // SAFETY: same pid; clears a helper that already exited on its
            // own (ECHILD is harmless there).
            unsafe { libc::waitpid(self.pid, std::ptr::null_mut(), libc::WNOHANG) };
        }
    }
}


/// The fork plumbing: the child either runs the real libpam conversation
/// (dlopen at runtime) or the scripted stub its parent names on its argv
/// (hermetic tests — see `pam_child` for why this is not an environment variable).
pub(super) struct ChildPair {
    pub(super) pid: libc::pid_t,
    pub(super) reader: BufReader<UnixStream>,
    pub(super) stream: UnixStream,
}

pub(super) fn spawn_child(
    stack: crate::pam_stack::PamStack,
    user: &str,
    stub_script: Option<&Path>,
) -> Option<ChildPair> {
    let helper = helper_path()?;
    let (child_end, parent_end) = UnixStream::pair().ok()?;
    let fd = child_end.as_raw_fd();
    // The helper inherits this descriptor: clear close-on-exec so it survives the
    // exec, and name it in argv so the child knows which one it is. Checked —
    // the failure it used to swallow is the one that matters most.
    if let Err(error) = inherit(fd) {
        complain(&format!(
            "pam helper: cannot hand the socket to the child ({error})"
        ));
        return None;
    }
    let mut command = std::process::Command::new(helper);
    command
        .arg("--fd")
        .arg(fd.to_string())
        .arg("--config-dir")
        .arg(stack.dir())
        .arg("--service")
        .arg(stack.service())
        .arg("--user")
        .arg(user);
    if let Some(script) = stub_script {
        command.arg("--stub-script").arg(script);
    }
    let child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::inherit())
        .spawn()
        .map_err(|error| complain(&format!("pam helper could not start: {error}")))
        .ok()?;
    // The helper holds the only handle to its end now; closing ours is what makes
    // its exit visible here as end-of-stream.
    drop(child_end);
    let pid = child.id() as libc::pid_t;
    // `Child`'s drop neither kills nor reaps, which is exactly what we want:
    // ownership of the pid belongs to `ChildHandle` (SIGKILL on drop, `waitpid`
    // to collect), the same as it did when this process did the forking.
    drop(child);
    let reader = BufReader::new(parent_end.try_clone().ok()?);
    Some(ChildPair {
        pid,
        reader,
        stream: parent_end,
    })
}

/// Where the helper binary is: an explicit path, `$PATH`, or beside this
/// executable.
///
/// Three rules because there is no single right answer. A packaged application
/// installs the helper next to itself; a distribution puts it on `$PATH`; a host
/// that loads the app as a library (hot reload, a compositor plugin) has to name
/// it, because `current_exe()` is then the *host* binary. First hit wins, and a
/// miss is an error naming all three — never a fall back to `fork`, which is the
/// hazard this exists to remove.
fn helper_path() -> Option<PathBuf> {
    const NAME: &str = "riode-pam-helper";
    if let Some(named) = std::env::var_os("RIODE_PAM_HELPER") {
        let named = PathBuf::from(named);
        if is_executable(&named) {
            return Some(named);
        }
        complain(&format!(
            "RIODE_PAM_HELPER names nothing runnable: {}",
            named.display()
        ));
        return None;
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join(NAME);
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        // Walk up from the executable: a packaged app puts the helper beside
        // itself, while a test binary sits several levels down under cargo's
        // `deps/` or `build-dir` layout with the bins a level or two above.
        for dir in exe.ancestors().skip(1).take(6) {
            let candidate = dir.join(NAME);
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    complain(&format!(
        "pam helper `{NAME}` not found: install it beside the app, put it on $PATH, or name it in \
         RIODE_PAM_HELPER. PAM authentication cannot start without it"
    ));
    None
}

/// Says, on stderr as well as in the log, that PAM cannot start and why.
///
/// A refused authentication is the one failure a user will notice and cannot
/// diagnose, so it is never left to a tracing subscriber that may not exist: the
/// line is written directly, and its write error dropped (`eprintln!` panics when
/// stderr is gone, which would turn a failed login into a crash).
/// Clear `FD_CLOEXEC` on `fd` so a child inherits it across `exec`.
///
/// `fcntl` answers a value, not a convention. Ignoring it left the descriptor
/// close-on-exec, so the helper started with no socket at all: it then blocked on
/// a read that could never arrive, or died on its first write, and what the parent
/// reported was a login that timed out — with nothing in it about the cause.
fn inherit(fd: std::os::fd::RawFd) -> std::io::Result<()> {
    // SAFETY: fcntl on our own descriptor, before the spawn, in the same process.
    let cleared = unsafe { libc::fcntl(fd, libc::F_SETFD, 0) };
    if cleared < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

fn complain(problem: &str) {
    tracing::error!(target: "riode::toolkit", "{problem}");
    use std::io::Write;
    drop(writeln!(std::io::stderr(), "riode: {problem}"));
}

/// Whether `path` is a file this user may execute.
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

pub(super) fn pump_child(mut reader: BufReader<UnixStream>, sender: BridgeSender<PamEvent>) {
    loop {
        match Frames::new(&mut reader).read() {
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

#[cfg(test)]
mod inherit_tests {
    use super::inherit;
    use std::os::fd::AsRawFd;

    #[test]
    fn inheriting_a_live_descriptor_clears_close_on_exec() {
        let (stream, _peer) = std::os::unix::net::UnixStream::pair().expect("pair");
        inherit(stream.as_raw_fd()).expect("inherit");
        // SAFETY: F_GETFD on a descriptor this test owns.
        let flags = unsafe { libc::fcntl(stream.as_raw_fd(), libc::F_GETFD) };
        assert!(flags >= 0);
        assert_eq!(flags & libc::FD_CLOEXEC, 0, "the child must inherit it");
    }

    #[test]
    fn inheriting_a_descriptor_that_is_not_there_is_an_error() {
        let error = inherit(-1).expect_err("there is no descriptor -1");
        assert_eq!(error.raw_os_error(), Some(libc::EBADF));
    }
}
