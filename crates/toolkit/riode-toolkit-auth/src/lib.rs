// Responsibility: Facade of riode-toolkit-auth — PAM conversations and greetd sessions.

mod greetd;
mod helper;
mod pam;
mod pam_appdata;
mod pam_child;
mod pam_replies;
mod pam_fork;
mod pam_heads;
mod pam_stack;
mod secret;
mod wire;

pub use greetd::{
    exchange, read_response, run_auth, GreetdMessageType, GreetdRequest, GreetdResponse, GreetdStep,
    DEFAULT_SOCKET,
};
pub use pam::{apply_event, PamConversation, Prompt};
pub use pam_stack::PamStack;
pub use secret::{Secret, SecretError};
pub use wire::{PamEvent, PamMessage, PamResponse, PamResult};

#[doc(hidden)]
pub use helper::run_helper;

use riode_core::reactive::ReactiveRuntime;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// How long greetd waits for a reply per exchange.
pub const GREETD_TIMEOUT: Duration = Duration::from_secs(30);

/// A fresh PAM conversation head. `start(PamStack::Polkit, user)` forks the
/// helper child; prompts surface through the message/response signals.
/// A PAM conversation, as a lock screen would drive it:
///
/// ```rust,no_run
/// use riode_toolkit_auth::{use_pam, auth_greetd, GreetdStep, PamStack, Secret};
/// use std::{cell::RefCell, rc::Rc};
///
/// let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
/// let pam = use_pam(runtime);
/// pam.start(PamStack::Polkit, "emilien");
/// pam.message().watch(|message| {
///     if let Some(message) = message {
///         println!("{} (echo: {})", message.message, message.echo);
///     }
/// });
/// // The prompt is the licence to answer it: no prompt, no call.
/// if let Some(prompt) = pam.prompt() {
///     prompt.respond(Secret::new("hunter2").expect("no NUL"));
/// }
/// pam.abort(); // kills the child, result becomes Aborted
///
/// // greeter shells (which ARE the session manager) use greetd instead:
/// let step = auth_greetd("emilien", &["rio-shell".to_string()], |_secret| {
///     Some("hunter2".into())
/// });
/// matches!(step, GreetdStep::Authenticated | GreetdStep::Failed(_));
/// ```
pub fn use_pam(runtime: Rc<RefCell<ReactiveRuntime>>) -> PamConversation {
    PamConversation::new(runtime)
}

/// One full greetd auth conversation, blocking. Designed for greeter shells
/// (which ARE the session manager); call on a backend thread. `answers`
/// yields one response per auth message — return `None` to cancel.
pub fn auth_greetd(
    username: &str,
    cmd: &[String],
    answers: impl FnMut(bool) -> Option<String>,
) -> GreetdStep {
    let socket = std::env::var("GREETD_SOCK").unwrap_or_else(|_| DEFAULT_SOCKET.to_string());
    run_auth(&socket, username, cmd, answers, GREETD_TIMEOUT)
}
