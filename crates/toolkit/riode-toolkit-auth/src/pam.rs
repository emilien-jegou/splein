// Responsibility: The PAM conversation head — start/respond/abort as reactive state.

use crate::pam_fork::{pump_child, reap_if_exited, spawn_child, ChildHandle};
use crate::wire::{write_event, PamEvent, PamMessage, PamResult};
use riode_core::reactive::{ReactiveRuntime, Signal};
use riode_toolkit_common::{Bridge, Subscription};
use std::cell::RefCell;
use std::io::BufWriter;
use std::rc::Rc;

/// The directory every conversation resolves its stack in.
///
/// One constant, not a parameter: the helper runs with libpam linked in, so the
/// directory decides which code PAM executes. A stack name from this directory is
/// auditable (`dpkg -S /etc/pam.d/<service>`); a path from a caller is not.
const PAM_DIR: &str = "/etc/pam.d";

/// The conversation as reactive state. Mirrors quickshell's `Pam` hook:
/// prompts surface one at a time, `respond()` answers the current prompt,
/// `abort()` kills the child, `completed()` carries the final result.
#[derive(Clone)]
pub struct PamConversation {
    active: Signal<bool>,
    message: Signal<Option<PamMessage>>,
    response_required: Signal<bool>,
    result: Signal<Option<PamResult>>,
    /// How many conversations this head has started.
    ///
    /// `active` says whether one is running, which cannot tell a restart from a
    /// session that never stopped; a retry is exactly the difference, so the
    /// count is what pins it.
    sessions: Signal<u64>,
    child: Rc<RefCell<Option<ChildHandle>>>,
    /// The bridge from the pump thread; kept alive on the head so the
    /// registered pump (see `new`) drains it onto the reactive thread.
    bridge: Rc<RefCell<Option<Bridge<PamEvent>>>>,
    /// A recorded conversation to play instead of talking to libpam, handed to the helper on its
    /// argv. Only a test build can set it ([`use_stub_script`](Self::use_stub_script) is
    /// `#[cfg(test)]`), so a shipped binary's head is always `None` — which is the fix for
    /// `roadmap/audit.md` H6: the switch that turns authentication into a script is not something
    /// the ambient environment can flip.
    stub_script: Option<std::path::PathBuf>,
    /// The pump registration, held for its `Drop`: the registration
    /// ends when the head does.
    _lease: Option<Subscription>,
}

impl PamConversation {
    /// A fresh conversation head: idle, no child, no result.
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        let bridge = Rc::new(RefCell::new(None));
        // Drain the conversation's bridge whenever the host pumps this runtime;
        // the lease is held by the head, so the registration ends with it.
        let slot = Rc::clone(&bridge);
        let lease = Subscription::new(&runtime, Rc::new(move || {
            slot.borrow().as_ref().map_or(0, |bridge: &Bridge<PamEvent>| bridge.pump())
        }));
        Self {
            _lease: Some(lease),
            active: Signal::new(Rc::clone(&runtime), false),
            message: Signal::new(Rc::clone(&runtime), None),
            response_required: Signal::new(Rc::clone(&runtime), false),
            result: Signal::new(Rc::clone(&runtime), None),
            sessions: Signal::new(Rc::clone(&runtime), 0),
            child: Rc::new(RefCell::new(None)),
            bridge,
            stub_script: None,
        }
    }

    /// Plays `script` instead of talking to libpam. Test builds only, by construction.
    #[cfg(test)]
    pub(crate) fn use_stub_script(&mut self, script: impl Into<std::path::PathBuf>) {
        self.stub_script = Some(script.into());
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

    /// How many conversations this head has started — the retry counter a
    /// caller can see.
    pub fn sessions(&self) -> Signal<u64> {
        self.sessions
    }

    /// Starts an authentication conversation: forks the helper child (the
    /// libpam linker lives there, never in the shell — quickshell's design).
    /// The child's events surface through the signals.
    ///
    /// `service` names an **installed** stack (`/etc/pam.d/<service>`), and the
    /// directory is not a parameter. It used to be: the helper runs in another
    /// process with the libpam linker in it, so a caller that could name a
    /// directory could point the conversation at a stack it wrote itself and have
    /// it executed there. A greeter that ships its own file installs it like every
    /// other service; when a real case needs another directory, it gets a named
    /// variant on a [`PamStack`]-style argument rather than a free string.
    pub fn start(&self, service: &str, user: &str) {
        self.sessions.set(self.sessions.get() + 1);
        let config_dir = PAM_DIR;
        if self.child.borrow().is_some() {
            if self.active.get() {
                return; // one conversation at a time
            }
            // Stale handle: the conversation ended (Exit event) but only the
            // signals observed it — clear the handle and reap the exited
            // child, or no second conversation could ever start.
            if let Some(handle) = self.child.borrow_mut().take() {
                reap_if_exited(handle.pid);
            }
        }
        let Some(pair) = spawn_child(config_dir, service, user, self.stub_script.as_deref()) else {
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
        *self.bridge.borrow_mut() = Some(bridge);
        std::thread::Builder::new()
            .name("riode-pam-conv".into())
            .spawn(move || pump_child(pair.reader, sender))
            .expect("spawn pam conversation pump");
    }

    /// Drains the conversation's bridge onto the signals. The host's
    /// `pump_all` calls this through the registered drain; exposed for tests.
    pub fn pump(&self) -> usize {
        self.bridge.borrow().as_ref().map_or(0, |bridge| bridge.pump())
    }

    /// Answers the current prompt, and no-ops unless one is awaited.
    ///
    /// The guard is the protocol's, not politeness: the helper blocks in a
    /// lockstep read, so a response written when nothing asked for it becomes the
    /// answer to the *next* prompt — the user's password lands in the wrong field
    /// and every later answer is off by one.
    ///
    /// The `consumed` flag that used to be a parameter is gone with the wire
    /// field it fed: it claimed to mirror pam's `PAM_DISAUTHTOK` handling, no
    /// helper ever read it (see `pam_child`), and the one caller hardcoded `true`
    /// for a field that is `echo: false` by definition.
    pub fn respond(&self, response: &str) {
        if !self.response_required.get() {
            return;
        }
        let mut borrowed = self.child.borrow_mut();
        let Some(handle) = borrowed.as_mut() else {
            return;
        };
        let event = PamEvent::Response(crate::wire::PamResponse {
            response: response.to_string(),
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
        // Dropping the sole handle kills and reaps exactly once. Doing that
        // here and then letting Drop run would signal a PID after waitpid has
        // released it for reuse.
        drop(handle);
        self.finish(PamResult::Aborted);
    }


    fn finish(&self, result: PamResult) {
        self.child.borrow_mut().take();
        *self.bridge.borrow_mut() = None;
        self.active.set(false);
        self.response_required.set(false);
        self.message.set(None);
        self.result.set(Some(result));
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
            response_required.set(pam_message.response_required);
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

#[cfg(test)]
mod tests {
    // The stub is a process-global env var, and tests run on parallel threads:
    // the two stub sessions serialize on this lock or they race each other's
    // forked children.
    // The stub used to be a process-wide environment variable, so the two tests that play one had
    // to be serialised. It is now a field on the head and an argument to the child, which leaves
    // nothing shared and no reason to take a lock.
    
    use super::*;
    use riode_core::reactive::ambient_guard;

    fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
        Rc::new(RefCell::new(ReactiveRuntime::new()))
    }

    #[test]
    fn informational_pam_message_does_not_wait_for_a_response() {
        let rt = runtime();
        let _ambient = ambient_guard(&rt);
        let active = Signal::new(Rc::clone(&rt), true);
        let message = Signal::new(Rc::clone(&rt), None);
        let response_required = Signal::new(Rc::clone(&rt), false);
        let result = Signal::new(Rc::clone(&rt), None);
        apply_event(
            &active,
            &message,
            &response_required,
            &result,
            &PamEvent::Message(PamMessage {
                message: "Information".into(),
                echo: false,
                error: false,
                response_required: false,
            }),
        );
        assert!(!response_required.get());
    }

    #[test]
    fn abort_kills_and_reaps_the_child_once() {
        let script = std::env::temp_dir().join(format!("riode-pam-abort-{}", std::process::id()));
        std::fs::write(
            &script,
            "{\"Message\":{\"message\":\"Password:\",\"echo\":false,\"error\":false,\"response_required\":true}}\n",
        )
        .expect("write stub script");
        let rt = runtime();
        let _ambient = ambient_guard(&rt);
        let mut pam = PamConversation::new(rt);
        pam.use_stub_script(&script);
        pam.start("polkit-1", "emilien");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while pam.message().get().is_none() {
            pam.pump();
            assert!(std::time::Instant::now() < deadline, "child did not prompt");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        pam.abort();
        assert_eq!(pam.result().get(), Some(PamResult::Aborted));
        assert!(!pam.active().get());
        std::fs::remove_file(script).expect("remove stub script");
    }

    /// Regression: a conversation that ended on its own (Exit event) left the
    /// child handle in place, so `start()` silently refused to ever run again.
    #[test]
    fn a_finished_conversation_allows_a_fresh_start() {
        let script = std::env::temp_dir().join(format!("riode-pam-stub-{}", std::process::id()));
        std::fs::write(&script, "{\"Exit\":\"Success\"}\n").expect("write stub script");
        let rt = runtime();
        let _ambient = ambient_guard(&rt);
        let mut pam = PamConversation::new(rt);
        pam.use_stub_script(&script); // named on the helper's argv, not exported
        for round in 0..2 {
            pam.start("polkit-1", "emilien");
            assert!(pam.active().get(), "round {round}: conversation should be active");
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while pam.result().get().is_none() {
                pam.pump(); // the host's pump_all drains through the registered pump
                assert!(std::time::Instant::now() < deadline, "round {round}: never finished");
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert_eq!(pam.result().get(), Some(PamResult::Success));
            assert!(!pam.active().get());
        }
        std::fs::remove_file(script).expect("remove stub script");
    }
}
