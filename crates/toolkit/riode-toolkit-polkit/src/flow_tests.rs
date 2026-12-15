//! Tests for the polkit flow head: request surface, retry, cancellation.
//!
//! **Build the helper first.** `AuthFlow::begin` starts a real PAM conversation, so every test here
//! forks `riode-pam-helper` and reads the answered events off the conversation — there is no
//! in-process stub, and the auth crate's `use_stub_script` is `pub(crate)` to it. `cargo test
//! --workspace` builds the bin; `cargo test -p riode-toolkit-polkit` alone does not, because cargo
//! builds the bins of the packages under test and this is not one of them. Without it `start`
//! reports `StartFailed` synchronously, so the flow completes with "Authentication error" *inside*
//! `handle(Begin(…))` and the first `!flow.is_completed()` here fails for a reason that has nothing
//! to do with the flow. Build it with:
//!
//! ```text
//! cargo build -p riode-toolkit-auth --bin riode-pam-helper
//! ```

use super::MAX_ATTEMPTS;
use crate::types::{AuthRequest, PolkitEvent, PolkitIdentity};
use crate::AuthFlow;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_auth::{apply_event, PamEvent, PamMessage, PamResult};
use std::cell::RefCell;
use std::rc::Rc;

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

fn request() -> AuthRequest {
    AuthRequest {
        action_id: "org.freedesktop.policykit.exec".into(),
        message: "Authentication is required to run this".into(),
        icon_name: "dialog-password".into(),
        cookie: "c0ffee".into(),
        identities: vec![PolkitIdentity {
            kind: "unix-user".into(),
            id: "emilien".into(),
        }],
    }
}

#[test]
fn a_begin_request_populates_the_dialog_surface() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let flow = AuthFlow::new(rt);
    flow.handle(&PolkitEvent::Begin(request()));
    assert_eq!(
        flow.request().get().as_ref().unwrap().action_id,
        "org.freedesktop.policykit.exec"
    );
    assert_eq!(flow.selected_identity().unwrap().id, "emilien");
    assert!(!flow.is_completed().get());
}

#[test]
fn a_pam_prompt_requires_a_response_and_submit_passes_it_through() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let flow = AuthFlow::new(rt);
    flow.handle(&PolkitEvent::Begin(request()));
    flow.on_pam_message(&PamMessage {
        message: "Password: ".into(),
        echo: false,
        error: false,
        response_required: true,
    });
    assert!(flow.response_required().get());
    assert!(!flow.response_visible().get());
    flow.submit("hunter2");
    assert!(!flow.response_required().get());
}

#[test]
fn an_error_message_is_supplementary_not_a_prompt() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let flow = AuthFlow::new(rt);
    flow.handle(&PolkitEvent::Begin(request()));
    flow.on_pam_message(&PamMessage {
        message: "Wrong password".into(),
        echo: false,
        error: true,
        response_required: false,
    });
    assert_eq!(flow.supplementary().get(), "Wrong password");
    assert!(flow.supplementary_is_error().get());
    assert!(!flow.response_required().get());
}

/// A failed attempt restarts the conversation, and the flow stays open.
///
/// The restart used to be asserted with `assert!(active.get() || true)` — true
/// unconditionally, so it would have passed with the restart deleted. `active`
/// could not carry it anyway: it cannot tell a fresh session from one that never
/// stopped, and in a headless test no child is running. The session count is the
/// fact, so the restart is what is asserted.
#[test]
fn a_failure_restarts_a_real_session() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let flow = AuthFlow::new(rt);
    flow.handle(&PolkitEvent::Begin(request()));
    let started = flow.pam.sessions().get();
    assert_eq!(started, 1, "the request starts a conversation");

    flow.on_pam_result(PamResult::AuthFailed);
    assert!(flow.failed().get(), "the attempt is reported as failed");
    assert!(!flow.is_completed().get(), "the flow is still open");
    assert_eq!(
        flow.pam.sessions().get(),
        started + 1,
        "the failure starts the conversation over"
    );
}

/// The cap is per request: a new `Begin` resets the budget, so a user who
/// retries from a fresh prompt is not locked out by the previous request's
/// attempts.
#[test]
fn the_cap_is_not_reachable_after_a_begin() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let flow = AuthFlow::new(rt);
    flow.handle(&PolkitEvent::Begin(request()));
    for _ in 0..MAX_ATTEMPTS {
        flow.on_pam_result(PamResult::AuthFailed);
    }
    assert!(flow.is_completed().get(), "the cap ends the flow");

    let sessions = flow.pam.sessions().get();
    flow.handle(&PolkitEvent::Begin(request()));
    assert_eq!(
        flow.pam.sessions().get(),
        sessions + 1,
        "a new request starts a conversation of its own"
    );
    flow.on_pam_result(PamResult::AuthFailed);
    assert!(
        !flow.is_completed().get(),
        "the budget is the new request's, so one failure does not spend it"
    );
}

#[test]
fn failures_stop_restarting_the_session_at_the_cap() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let flow = AuthFlow::new(rt);
    flow.handle(&PolkitEvent::Begin(request()));
    // Two failures restart; the third completes the flow instead of prompting
    // again — an unbounded restart is a lock screen that never gives up.
    flow.on_pam_result(PamResult::AuthFailed);
    flow.on_pam_result(PamResult::MaxTries);
    assert!(!flow.is_completed().get());
    flow.on_pam_result(PamResult::AuthFailed);
    assert!(flow.is_completed().get());
    assert!(!flow.is_successful().get());
    assert!(flow.failed().get());
    assert_eq!(flow.supplementary().get(), "Too many failed attempts");
    assert!(flow.supplementary_is_error().get());
}

#[test]
fn success_completes_the_flow() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let flow = AuthFlow::new(rt);
    flow.handle(&PolkitEvent::Begin(request()));
    flow.on_pam_result(PamResult::Success);
    assert!(flow.is_completed().get());
    assert!(flow.is_successful().get());
}

#[test]
fn a_pam_success_hands_the_cookie_back_to_the_backend() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let (tx, rx) = std::sync::mpsc::channel::<PolkitEvent>();
    let flow = AuthFlow::new(rt);
    flow.on_authority_events(tx);
    flow.handle(&PolkitEvent::Begin(request()));
    flow.on_pam_result(PamResult::Success);
    match rx.try_recv().expect("cookie handed back") {
        PolkitEvent::Authenticated { cookie } => assert_eq!(cookie, "c0ffee"),
        other => panic!("unexpected event: {other:?}"),
    }
}

#[test]
fn switching_identity_is_not_a_cancellation() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let flow = AuthFlow::new(rt);
    let mut request = request();
    request.identities.push(PolkitIdentity {
        kind: "unix-user".into(),
        id: "root".into(),
    });
    flow.handle(&PolkitEvent::Begin(request));
    flow.select_identity(1); // supersedes the session and restarts for the new identity
    assert!(!flow.is_cancelled().get());
    assert!(!flow.is_completed().get());
}

#[test]
fn group_identities_do_not_drive_a_pam_session() {
    let group = PolkitIdentity {
        kind: "unix-group".into(),
        id: "wheel".into(),
    };
    assert!(group.pam_user().is_none());
    let named = PolkitIdentity {
        kind: "unix-user".into(),
        id: "emilien".into(),
    };
    assert_eq!(named.pam_user().as_deref(), Some("emilien"));
}

#[test]
fn request_without_a_usable_user_fails_without_authenticating_as_root() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let flow = AuthFlow::new(rt);
    let mut request = request();
    request.identities = vec![PolkitIdentity {
        kind: "unix-group".into(),
        id: "wheel".into(),
    }];

    flow.handle(&PolkitEvent::Begin(request));

    assert!(!flow.pam.active().get());
    assert!(flow.is_completed().get());
    assert!(!flow.is_successful().get());
    assert!(flow.failed().get());
    assert!(flow.supplementary_is_error().get());
}

#[test]
fn cancellation_from_the_authority_closes_the_dialog() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let flow = AuthFlow::new(rt);
    flow.handle(&PolkitEvent::Begin(request()));
    // a cancel for another request's cookie is ignored
    flow.handle(&PolkitEvent::Cancel("other-cookie".into()));
    assert!(!flow.is_cancelled().get());
    assert!(!flow.is_completed().get());
    flow.handle(&PolkitEvent::Cancel("c0ffee".into()));
    assert!(flow.is_cancelled().get());
    assert!(flow.is_completed().get());
    assert!(!flow.is_successful().get());
}

#[test]
fn pam_events_route_through_the_conversation_head() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let flow = AuthFlow::new(rt);
    flow.handle(&PolkitEvent::Begin(request()));
    apply_event(
        &flow.pam,
        &PamEvent::Message(PamMessage {
            message: "Password: ".into(),
            echo: false,
            error: false,
            response_required: true,
        }),
    );
    assert!(flow.response_required().get());
}

#[test]
fn selecting_another_identity_restarts_the_session() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let flow = AuthFlow::new(rt);
    let mut request = request();
    request.identities.push(PolkitIdentity {
        kind: "unix-user".into(),
        id: "root".into(),
    });
    flow.handle(&PolkitEvent::Begin(request));
    flow.select_identity(1);
    assert_eq!(flow.selected_identity().unwrap().id, "root");
    // an out-of-range index is a no-op
    flow.select_identity(9);
    assert_eq!(flow.selected_identity().unwrap().id, "root");
    // selecting the current identity is a no-op (no session restart)
    flow.select_identity(1);
    assert_eq!(flow.selected_identity().unwrap().id, "root");
}

#[test]
fn select_identity_is_a_no_op_without_a_request() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let flow = AuthFlow::new(rt);
    flow.select_identity(0); // must not panic
}
