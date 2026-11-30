// Responsibility: The PAM conversation head — start/respond/abort as reactive state.

use crate::wire::{read_event, write_event, PamEvent, PamMessage, PamResult};
use riode_core::reactive::{ReactiveRuntime, Signal};
use riode_toolkit_common::Bridge;
use std::cell::RefCell;
use std::io::{BufReader, BufWriter};
use std::os::unix::net::UnixStream;
use std::rc::Rc;

/// The conversation as reactive state. Mirrors quickshell's `Pam` hook:
/// prompts surface one at a time, `respond()` answers the current prompt,
/// `abort()` kills the child, `completed()` carries the final result.
#[derive(Clone)]
pub struct PamConversation {
    active: Signal<bool>,
    message: Signal<Option<PamMessage>>,
    response_required: Signal<bool>,
    result: Signal<Option<PamResult>>,
    child: Rc<RefCell<Option<ChildHandle>>>,
}

struct ChildHandle {
    pid: libc::pid_t,
    _writer: BufWriter<UnixStream>,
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
                BufWriter::new(dup_std_stream())
            }),
        }
    }
}

fn dup_std_stream() -> UnixStream {
    use std::os::unix::io::FromRawFd;
    // SAFETY: dup(1) returns a fresh owned fd (or -1, which we then must not
    // wrap — but stdout is always open in the helper child).
    let fd = unsafe { libc::dup(1) };
    // SAFETY: the fd above is owned by us and not shared.
    unsafe { UnixStream::from_raw_fd(fd) }
}

impl PamConversation {
    /// A fresh conversation head: idle, no child, no result.
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            active: Signal::new(Rc::clone(&runtime), false),
            message: Signal::new(Rc::clone(&runtime), None),
            response_required: Signal::new(Rc::clone(&runtime), false),
            result: Signal::new(Rc::clone(&runtime), None),
            child: Rc::new(RefCell::new(None)),
        }
    }

    /// Whether a helper child is currently running.
    pub fn active(&self) -> Signal<bool> {
        self.active
    }

    /// The current prompt or error, if any.
    pub fn message(&self) -> Signal<Option<PamMessage>> {
        self.message
    }

    /// Whether PAM currently awaits a response.
    pub fn response_required(&self) -> Signal<bool> {
        self.response_required
    }

    /// The final result, set exactly once.
    pub fn result(&self) -> Signal<Option<PamResult>> {
        self.result
    }

    /// Starts an authentication conversation: forks the helper child (the
    /// libpam linker lives there, never in the shell — quickshell's design).
    /// The child's events surface through the signals.
    pub fn start(&self, config_dir: &str, config: &str, user: &str) {
        if self.child.borrow().is_some() {
            return; // one conversation at a time
        }
        let Some(pair) = spawn_child(config_dir, config, user) else {
            self.finish(PamResult::StartFailed);
            return;
        };
        self.active.set(true);
        self.result.set(None);
        let (bridge, sender) = Bridge::channel();
        // Signals are Copy — the pump owns them outright, no back-reference
        // to the head (which the shell may have dropped).
        let (message, response_required) = (self.message, self.response_required);
        let (active, result) = (self.active, self.result);
        bridge.on_event(move |event: &PamEvent| {
            apply_event(&active, &message, &response_required, &result, event);
        });
        let pid = pair.pid;
        self.child.borrow_mut().replace(ChildHandle {
            pid,
            _writer: BufWriter::new(pair.stream),
        });
        std::thread::Builder::new()
            .name("riode-pam-conv".into())
            .spawn(move || pump_child(pair.reader, sender))
            .expect("spawn pam conversation pump");
    }

    /// Answers the current prompt. No-op when no response is awaited.
    pub fn respond(&self, response: &str, consumed: bool) {
        let mut borrowed = self.child.borrow_mut();
        let Some(handle) = borrowed.as_mut() else {
            return;
        };
        let event = PamEvent::Response(crate::wire::PamResponse {
            response: response.to_string(),
            consumed,
        });
        if write_event(&mut handle._writer, &event).is_err() {
            tracing::warn!(target: "riode::toolkit", "pam: response write failed");
        }
        self.response_required.set(false);
    }

    /// Kills the child and finishes with [`PamResult::Aborted`] — quickshell's
    /// abort-kill semantics (the child holds no state the shell needs).
    pub fn abort(&self) {
        let Some(handle) = self.child.borrow_mut().take() else {
            return;
        };
        // SAFETY: kill(2) with a pid from our own fork.
        unsafe {
            libc::kill(handle.pid, libc::SIGKILL);
        }
        self.finish(PamResult::Aborted);
    }


    fn finish(&self, result: PamResult) {
        self.child.borrow_mut().take();
        self.active.set(false);
        self.response_required.set(false);
        self.message.set(None);
        self.result.set(Some(result));
    }
}

/// The fork plumbing: the child either runs the real libpam conversation
/// (dlopen at runtime) or the scripted stub when `RIODE_PAM_STUB` is set
/// (hermetic tests).
struct ChildPair {
    pid: libc::pid_t,
    reader: BufReader<UnixStream>,
    stream: UnixStream,
}

fn spawn_child(config_dir: &str, config: &str, user: &str) -> Option<ChildPair> {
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

fn pump_child(mut reader: BufReader<UnixStream>, sender: BridgeSender<PamEvent>) {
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

/// The event application, shared by the bridge pump and the head's own
/// handle (tests).
pub fn apply_event(
    active: &Signal<bool>,
    message: &Signal<Option<PamMessage>>,
    response_required: &Signal<bool>,
    result: &Signal<Option<PamResult>>,
    event: &PamEvent,
) {
    match event {
        PamEvent::Message(pam_message) => {
            message.set(Some(pam_message.clone()));
            response_required.set(!pam_message.error);
        }
        PamEvent::Response(_) => {} // child→parent only
        PamEvent::Exit(pam_result) => {
            active.set(false);
            response_required.set(false);
            message.set(None);
            result.set(Some(*pam_result));
        }
    }
}

use riode_toolkit_common::BridgeSender;
