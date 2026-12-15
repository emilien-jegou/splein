// Responsibility: The polkit flow — one auth request's reactive conversation.

use crate::types::{AuthRequest, PolkitEvent, PolkitIdentity};
use riode_core::reactive::{ReactiveRuntime, Signal};
use riode_toolkit_auth::{PamConversation, PamResult, Secret};
use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::Sender;

/// How many failed attempts one request gets before the flow completes.
///
/// The PAM conversation restarts on `AuthFailed` (the user may retry, which is
/// quickshell's rule), but *unboundedly* restarting turns a wrong password into
/// an infinite loop that re-prompts forever — the authority never cancels, so
/// nothing else stops it. Three is PAM's own `PAM_MAXTRIES` shape and the
/// cooldown's stand-in: after it, the flow completes as failed and a retry means
/// a new request, which the caller makes on purpose.
const MAX_ATTEMPTS: u8 = 3;

/// The per-request conversation head, modelled on quickshell's `AuthFlow`.
///
/// What a view may do is answer prompts: `submit`, `cancel`, `select_identity`,
/// and read the signals. What it may not do is say what PAM concluded — the
/// transitions that carry a cookie are the flow's own, so a view cannot forge an
/// authority answer and the cookie has exactly one producer:
///
/// ```compile_fail
/// // `on_pam_result` is the flow's own transition, not a public door: there is
/// // no way to report a success that no PAM conversation reached.
/// let flow: riode_toolkit_polkit::AuthFlow = unimplemented!();
/// flow.on_pam_result(riode_toolkit_auth::PamResult::Success);
/// ```
#[derive(Clone)]
pub struct AuthFlow {
    /// The in-flight request, `None` while idle.
    request: Signal<Option<AuthRequest>>,
    /// Index into the request's identity list of the identity being authenticated.
    selected: Signal<usize>,
    /// Whether the conversation is waiting for user input.
    response_required: Signal<bool>,
    /// The prompt to show while `response_required` is true.
    prompt: Signal<String>,
    /// Whether typed input should be shown (false for passwords).
    response_visible: Signal<bool>,
    /// An extra message to show (errors and hints).
    supplementary: Signal<String>,
    /// Whether `supplementary` is an error rather than a hint.
    supplementary_is_error: Signal<bool>,
    /// Whether the request has finished (success, error, or cancellation).
    is_completed: Signal<bool>,
    /// Whether the conversation authenticated successfully.
    is_successful: Signal<bool>,
    /// Whether the request was cancelled (by the user or the authority).
    is_cancelled: Signal<bool>,
    /// Whether at least one attempt failed during this request.
    failed: Signal<bool>,
    /// Failed attempts in this request, capped by [`MAX_ATTEMPTS`].
    ///
    /// Shared across clones like `switching`: the watchers hold a clone of the
    /// head, so a plain field would be a copy per clone and the cap would never
    /// be reached.
    attempts: Rc<Cell<u8>>,
    /// The PAM conversation driving the session.
    pub(crate) pam: PamConversation,
    /// The agent backend's channel: a successful cookie is handed back so the
    /// backend can report `AuthenticationAgentResponse2` to the authority.
    authority_tx: RefCell<Option<Sender<PolkitEvent>>>,
}

impl AuthFlow {
    /// A fresh flow head: no request, idle PAM conversation.
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        let pam = PamConversation::new(Rc::clone(&runtime));
        fn fresh<T: Default + Clone>(runtime: &Rc<RefCell<ReactiveRuntime>>) -> Signal<T> {
            Signal::new(Rc::clone(runtime), T::default())
        }
        let flow = Self {
            request: fresh(&runtime),
            selected: fresh(&runtime),
            response_required: fresh(&runtime),
            prompt: fresh(&runtime),
            response_visible: fresh(&runtime),
            supplementary: fresh(&runtime),
            supplementary_is_error: fresh(&runtime),
            is_completed: fresh(&runtime),
            is_successful: fresh(&runtime),
            is_cancelled: fresh(&runtime),
            failed: fresh(&runtime),
            attempts: Rc::new(Cell::new(0)),
            pam,
            authority_tx: RefCell::new(None),
        };
        // Route the PAM conversation's own signals into the flow surface.
        {
            let head = flow.clone();
            flow.pam.message().watch(move |message| {
                if let Some(message) = message {
                    head.on_pam_message(message);
                }
            });
        }
        {
            let head = flow.clone();
            flow.pam.result().watch(move |result| {
                if let Some(result) = result {
                    head.on_pam_result(*result);
                }
            });
        }
        flow
    }

    /// The in-flight authentication request, from `Begin` until it completes.
    pub fn request(&self) -> Signal<Option<AuthRequest>> {
        self.request
    }

    /// The identity the conversation authenticates as (defaults to the
    /// first one the authority offered).
    pub fn selected_identity(&self) -> Option<PolkitIdentity> {
        self.request
            .get()
            .as_ref()
            .and_then(|request| request.identities.get(self.selected.get()).cloned())
    }

    /// Authenticates as a different identity (by index into the request's
    /// list). Aborts the current conversation and starts a fresh session —
    /// quickshell's rule: switching identity restarts the conversation.
    pub fn select_identity(&self, index: usize) {
        let Some(request) = self.request.get() else {
            return;
        };
        if index >= request.identities.len() || index == self.selected.get() {
            return;
        }
        self.selected.set(index);
        // A supersede, not an abort: the conversation is being *replaced*, so it has nobody to
        // answer and publishes no result. The `Aborted` that used to arrive here — caused by this
        // very call — is what the deleted `switching` cell existed to recognise.
        self.pam.supersede();
        self.start_session();
    }

    /// Whether the conversation is waiting for user input.
    pub fn response_required(&self) -> Signal<bool> {
        self.response_required
    }

    /// The prompt to show while `response_required` is true.
    pub fn prompt(&self) -> Signal<String> {
        self.prompt
    }

    /// Whether the input should be shown as typed (false for passwords).
    pub fn response_visible(&self) -> Signal<bool> {
        self.response_visible
    }

    /// An extra message to show (errors and hints); see `supplementary_is_error`.
    pub fn supplementary(&self) -> Signal<String> {
        self.supplementary
    }

    /// Whether `supplementary` is an error (red text) rather than a hint.
    pub fn supplementary_is_error(&self) -> Signal<bool> {
        self.supplementary_is_error
    }

    /// Whether the request has finished (success, error, or cancellation).
    pub fn is_completed(&self) -> Signal<bool> {
        self.is_completed
    }

    /// Whether the conversation authenticated successfully.
    pub fn is_successful(&self) -> Signal<bool> {
        self.is_successful
    }

    /// Whether the request was cancelled (by the user or the authority).
    pub fn is_cancelled(&self) -> Signal<bool> {
        self.is_cancelled
    }

    /// Whether at least one attempt has failed during this request
    /// (the session restarts, so failure does not complete the flow).
    pub fn failed(&self) -> Signal<bool> {
        self.failed
    }

    /// Applies one authority event. Runs on the reactive thread.
    /// Applies an event the *backend* delivered.
    ///
    /// Crate-only (`roadmap/audit.md` H7): `handle(Begin(request))` is the door that makes a flow
    /// believe the authority asked for something, and the invariant this module exists for is that
    /// the authority hears a cookie only after a real PAM success. The one caller is the bridge the
    /// agent thread owns.
    pub(crate) fn handle(&self, event: &PolkitEvent) {
        match event {
            PolkitEvent::Begin(request) => self.begin(request.clone()),
            // Only the cookie the authority began may cancel this flow; other
            // requests' cancels are not ours.
            PolkitEvent::Cancel(cookie) => {
                if self
                    .request
                    .get()
                    .as_ref()
                    .is_some_and(|r| r.cookie == *cookie)
                {
                    self.cancel();
                }
            }
            PolkitEvent::Authenticated { .. } => {} // flow→backend direction
        }
    }

    fn begin(&self, request: AuthRequest) {
        self.request.set(Some(request));
        self.attempts.set(0);
        self.selected.set(0);
        self.is_completed.set(false);
        self.is_successful.set(false);
        self.is_cancelled.set(false);
        self.failed.set(false);
        self.supplementary.set(String::new());
        self.supplementary_is_error.set(false);
        self.start_session();
    }

    /// Hands the finished cookie to the agent backend (which reports
    /// `AuthenticationAgentResponse2`). No-op without a backend channel.
    pub(crate) fn on_authority_events(&self, tx: Sender<PolkitEvent>) {
        *self.authority_tx.borrow_mut() = Some(tx);
    }

    fn start_session(&self) {
        let Some(user) = self.session_config() else {
            self.failed.set(true);
            self.is_completed.set(true);
            self.response_required.set(false);
            self.supplementary
                .set("No usable user identity was provided".into());
            self.supplementary_is_error.set(true);
            return;
        };
        self.pam.start(riode_toolkit_auth::PamStack::Polkit, &user);
    }

    /// The user name for the selected identity. The PAM stack is not a
    /// question: an authentication agent authenticates on `polkit-1`, and the
    /// stack is named by a [`PamStack`](riode_toolkit_auth::PamStack) variant
    /// rather than by a string this flow could compose.
    ///
    /// Only user identities can authenticate over PAM, so a group (or an
    /// unresolvable numeric id) falls back to the first user offered.
    fn session_config(&self) -> Option<String> {
        let identity = self
            .selected_identity()
            .and_then(|i| i.pam_user())
            .or_else(|| {
                self.request
                    .get()
                    .and_then(|request| request.identities.iter().find_map(|i| i.pam_user()))
            });
        identity
    }

    /// A PAM prompt arrived: forward it to the UI surface.
    pub(crate) fn on_pam_message(&self, message: &riode_toolkit_auth::PamMessage) {
        if message.error {
            self.supplementary.set(message.message.clone());
            self.supplementary_is_error.set(true);
            return;
        }
        self.response_required.set(true);
        self.prompt.set(message.message.clone());
        self.response_visible.set(message.echo);
    }

    /// The PAM conversation finished. `AuthFailed`/`MaxTries` restart the
    /// session (retry-on-failure); everything else completes the flow.
    pub(crate) fn on_pam_result(&self, result: PamResult) {
        match result {
            PamResult::Success => {
                self.is_completed.set(true);
                self.is_successful.set(true);
                // Report to the authority: it waits on the cookie.
                if let Some(request) = self.request.get() {
                    if let Some(tx) = self.authority_tx.borrow().as_ref() {
                        tx.send(PolkitEvent::Authenticated {
                            cookie: request.cookie,
                        })
                        .ok();
                    }
                }
            }
            PamResult::AuthFailed | PamResult::MaxTries => {
                self.failed.set(true);
                self.response_required.set(false);
                let attempts = self.attempts.get().saturating_add(1);
                self.attempts.set(attempts);
                if attempts >= MAX_ATTEMPTS {
                    // The cap, not the authority, ends this conversation: an
                    // unbounded restart loop re-prompts forever on a wrong
                    // password and nothing above it ever cancels.
                    self.is_completed.set(true);
                    self.supplementary
                        .set("Too many failed attempts".to_string());
                    self.supplementary_is_error.set(true);
                } else {
                    self.start_session();
                }
            }
            // `Aborted` here can only mean the authority (or the helper) ended the conversation:
            // an identity switch supersedes the conversation instead of aborting it, so it cannot
            // arrive at its own observer.
            PamResult::Aborted => self.cancel(),
            PamResult::StartFailed | PamResult::PamError => {
                self.failed.set(true);
                self.is_completed.set(true);
                self.supplementary.set("Authentication error".into());
                self.supplementary_is_error.set(true);
            }
        }
    }

    /// The user submitted a response (typically a password).
    ///
    /// The reply goes through the conversation's [`Prompt`](riode_toolkit_auth::Prompt)
    /// token, so a submit that arrives with nothing outstanding answers nothing —
    /// it cannot become the reply to whichever prompt comes next.
    pub fn submit(&self, value: &str) {
        // The reply is a `Secret`, and a value carrying a NUL cannot become one: refusing it here
        // is what stops the FFI boundary answering the authority with an empty password, which is a
        // real answer rather than an error.
        let Ok(secret) = Secret::new(value) else {
            self.response_required.set(false);
            tracing::warn!(
                target: "riode::toolkit",
                "polkit: a response carrying a NUL byte is not sent"
            );
            return;
        };
        self.response_required.set(false);
        match self.pam.prompt() {
            Some(prompt) => prompt.respond(secret),
            None => tracing::warn!(
                target: "riode::toolkit",
                "polkit: a submit with no prompt outstanding is not written"
            ),
        }
    }

    /// Cancelled — by the user or the authority.
    pub fn cancel(&self) {
        self.pam.abort();
        self.is_cancelled.set(true);
        self.is_completed.set(true);
    }
}

#[cfg(test)]
#[path = "flow_tests.rs"]
mod flow_tests;
