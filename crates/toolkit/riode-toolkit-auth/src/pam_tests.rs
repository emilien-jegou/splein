// Responsibility: PAM conversation head tests — stub-driven, no ambient switch.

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
    assert!(
        pam.prompt().is_none(),
        "an information message asks nothing"
    );
}

#[test]
fn an_unsolicited_response_never_reaches_the_child() {
    // The defect this pins: a reply written when nothing asked becomes the
    // answer to the next prompt. There is no call to make now — `prompt()`
    // hands out a token only while a prompt waits, and answering consumes it.
    let script = std::env::temp_dir().join(format!("riode-pam-unsolicited-{}", std::process::id()));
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

/// A supersede replaces the conversation, so it answers nobody: no result, and the surface is
/// idle again. This is the fact polkit's identity switch relies on — it used to call `abort`,
/// which publishes `Aborted`, and then had to remember that it had asked.
#[test]
fn a_supersede_publishes_no_result() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let pam = PamConversation::new(rt);
    pam.supersede();
    assert_eq!(
        pam.result().get(),
        None,
        "a replaced conversation answers nobody"
    );
    assert!(!pam.active().get());
    assert!(!pam.response_required().get());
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
        assert!(
            pam.active().get(),
            "round {round}: conversation should be active"
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while pam.result().get().is_none() {
            pam.pump(); // the host's pump_all drains through the registered pump
            assert!(
                std::time::Instant::now() < deadline,
                "round {round}: never finished"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(pam.result().get(), Some(PamResult::Success));
        assert!(!pam.active().get());
    }
    std::fs::remove_file(script).expect("remove stub script");
}
