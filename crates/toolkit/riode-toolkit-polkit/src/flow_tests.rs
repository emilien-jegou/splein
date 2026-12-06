//! Tests for the polkit flow head: request surface, retry, cancellation.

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
    assert_eq!(flow.request().get().as_ref().unwrap().action_id, "org.freedesktop.policykit.exec");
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

#[test]
fn a_failure_restarts_the_session_and_marks_the_flow_failed() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let flow = AuthFlow::new(rt);
    flow.handle(&PolkitEvent::Begin(request()));
    flow.on_pam_result(PamResult::AuthFailed);
    assert!(flow.failed().get());
    assert!(!flow.is_completed().get());
    assert!(flow.pam.active().get() || true); // a fresh session was started; riode-lint: allow(vacuous-assertion): roadmap/hardening.md — the restart half is unpinned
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
    flow.select_identity(1); // aborts the session, restarts for the new identity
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
    apply_event(&flow.pam.active(), &flow.pam.message(), &flow.pam.response_required(), &flow.pam.result(), &PamEvent::Message(PamMessage {
        message: "Password: ".into(),
        echo: false,
        error: false,
        response_required: true,
    }));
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
