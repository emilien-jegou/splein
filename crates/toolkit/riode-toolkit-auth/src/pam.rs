// Responsibility: The PAM conversation head — start/respond/abort as reactive state.

use crate::pam_fork::{pump_child, reap_if_exited, spawn_child, ChildHandle};
use crate::pam_heads::Heads;
use crate::pam_stack::PamStack;
use crate::secret::Secret;
use crate::wire::{Frames, PamEvent, PamMessage, PamResult};
use riode_core::reactive::{ReactiveRuntime, Signal};
use riode_toolkit_common::{Bridge, Subscription};
use std::cell::RefCell;
use std::io::BufWriter;
use std::rc::Rc;

/// The conversation as reactive state. Mirrors quickshell's `Pam` hook:
/// prompts surface one at a time, `respond()` answers the current prompt,
/// `abort()` kills the child, `completed()` carries the final result.
#[derive(Clone)]
pub struct PamConversation {
    /// The reactive heads one event may change, shared with the bridge handler.
    ///
    /// A value and not the head: the pump thread may outlive the shell, so its
    /// handler owns signals and counters rather than a back-reference to a
    /// conversation nobody holds any more.
    heads: Rc<Heads>,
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

/// The outstanding prompt — and the licence to answer it.
///
/// Produced only by [`PamConversation::prompt`], and consumed by
/// [`respond`](Self::respond). A caller that was never handed one has nothing to
/// pass, so there is no call that can answer a prompt it did not see: that is the
/// guard, a type rather than a `Signal<bool>` read a later edit could skip.
///
/// The ticket it carries is also the backstop: two tokens for one prompt are
/// possible (the accessor is cheap), and only the first reply matches.
pub struct Prompt {
    head: PamConversation,
    ticket: u64,
}

impl Prompt {
    /// Answers this prompt, consuming it.
    ///
    /// The answer is a [`Secret`]: a `&str` here would have to decide what to do with a NUL, and
    /// both decisions are wrong — `CString::new` at the far end used to answer the refusal with the
    /// *empty* password, which PAM accepts as a real answer.
    pub fn respond(self, response: Secret) {
        self.head.answer(self.ticket, response);
    }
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
            heads: Rc::new(Heads::new(&runtime)),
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
        self.heads.active
    }

    /// The current prompt or error, if any.
    pub fn message(&self) -> Signal<Option<PamMessage>> {
        self.heads.message
    }

    /// Whether PAM currently awaits a response — a *view*, for rendering.
    ///
    /// Answering goes through [`prompt`](Self::prompt): a boolean is something a
    /// caller can read at the wrong moment, a token is not.
    pub fn response_required(&self) -> Signal<bool> {
        self.heads.response_required
    }

    /// The final result, set exactly once.
    pub fn result(&self) -> Signal<Option<PamResult>> {
        self.heads.result
    }

    /// The outstanding prompt, when PAM is waiting on an answer.
    ///
    /// The only way to obtain a [`Prompt`], and answering consumes it.
    pub fn prompt(&self) -> Option<Prompt> {
        let ticket = self.heads.prompt_ticket()?;
        Some(Prompt {
            head: self.clone(),
            ticket,
        })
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
    /// `stack` names an **installed** stack from the closed set [`PamStack`], so
    /// neither the service name nor the directory is a caller's string. It used to
    /// be a directory parameter: the helper runs in another process with the
    /// libpam linker in it, so a caller that could name a directory could point
    /// the conversation at a stack it wrote itself and have it executed there. A
    /// stack that this crate does not ship is a variant to add, with the file it
    /// names installed like every other service.
    pub fn start(&self, stack: PamStack, user: &str) {
        self.sessions.set(self.sessions.get() + 1);
        if self.child.borrow().is_some() {
            if self.heads.active.get() {
                return; // one conversation at a time
            }
            // Stale handle: the conversation ended (Exit event) but only the
            // signals observed it — clear the handle and reap the exited
            // child, or no second conversation could ever start.
            if let Some(handle) = self.child.borrow_mut().take() {
                reap_if_exited(handle.pid);
            }
        }
        let Some(pair) = spawn_child(stack, user, self.stub_script.as_deref()) else {
            self.finish(PamResult::StartFailed);
            return;
        };
        self.heads.active.set(true);
        self.heads.result.set(None);
        let (bridge, sender) = Bridge::channel();
        // The heads and not the head: the pump owns what it needs outright, so a
        // conversation the shell dropped cannot be resurrected by an event.
        let heads = Rc::clone(&self.heads);
        bridge.on_event(move |event: &PamEvent| heads.apply(event));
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

    /// Writes a reply for `ticket`, and only if that ticket is still the
    /// outstanding prompt.
    ///
    /// The protocol is lockstep — the helper blocks in a read — so a reply
    /// written when nothing asked becomes the answer to the *next* prompt: the
    /// password lands in the wrong field and every later answer is off by one.
    /// [`Prompt`] is what makes that unwritable in the ordinary case; this check
    /// is the backstop for the one that remains (two tokens for one prompt).
    fn answer(&self, ticket: u64, response: Secret) {
        if self.heads.prompt_ticket() != Some(ticket) {
            tracing::warn!(
                target: "riode::toolkit",
                "pam: a prompt that was answered or superseded cannot be answered again"
            );
            return;
        }
        let mut borrowed = self.child.borrow_mut();
        let Some(handle) = borrowed.as_mut() else {
            return;
        };
        let event = PamEvent::Response(crate::wire::PamResponse { response });
        if Frames::new(&mut handle._writer).write(&event).is_err() {
            tracing::warn!(target: "riode::toolkit", "pam: response write failed");
        }
        self.heads.clear_prompt();
        self.heads.response_required.set(false);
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
        self.heads.active.set(false);
        self.heads.response_required.set(false);
        self.heads.clear_prompt();
        self.heads.message.set(None);
        self.heads.result.set(Some(result));
    }
}

/// Applies one conversation event to `conversation` — the same path the bridge
/// pump takes, exposed so a caller can drive a head without a child.
pub fn apply_event(conversation: &PamConversation, event: &PamEvent) {
    conversation.heads.apply(event);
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
        let pam = PamConversation::new(rt);
        apply_event(
            &pam,
            &PamEvent::Message(PamMessage {
                message: "Information".into(),
                echo: false,
                error: false,
                response_required: false,
            }),
        );
        assert!(!pam.response_required().get());
        assert!(pam.prompt().is_none(), "an information message asks nothing");
    }

    #[test]
    fn an_unsolicited_response_never_reaches_the_child() {
        // The defect this pins: a reply written when nothing asked becomes the
        // answer to the next prompt. There is no call to make now — `prompt()`
        // hands out a token only while a prompt waits, and answering consumes it.
        let script = std::env::temp_dir()
            .join(format!("riode-pam-unsolicited-{}", std::process::id()));
        std::fs::write(
            &script,
            "{\"Message\":{\"message\":\"Password:\",\"echo\":false,\"error\":false,\"response_required\":true}}\n",
        )
        .expect("write stub script");
        let rt = runtime();
        let _ambient = ambient_guard(&rt);
        let mut pam = PamConversation::new(rt);
        pam.use_stub_script(&script);
        pam.start(PamStack::Polkit, "emilien");

        // Nothing has been pumped: no message, so no prompt, so nothing to answer.
        assert!(
            pam.prompt().is_none(),
            "a reply cannot be written before the prompt is even seen"
        );

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while pam.prompt().is_none() {
            pam.pump();
            assert!(std::time::Instant::now() < deadline, "child did not prompt");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        // The one token answers; a second one for the same prompt is refused
        // rather than written as the answer to whatever comes next.
        let first = pam.prompt().expect("a prompt is waiting");
        let second = pam.prompt().expect("the accessor is cheap");
        first.respond(Secret::new("hunter2").expect("no NUL"));
        assert!(pam.prompt().is_none(), "answering consumes the prompt");
        assert!(!pam.response_required().get());
        second.respond(Secret::new("second answer").expect("no NUL"));

        pam.abort();
        std::fs::remove_file(script).expect("remove stub script");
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
        pam.start(PamStack::Polkit, "emilien");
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
            pam.start(PamStack::Polkit, "emilien");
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
