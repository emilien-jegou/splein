//! Tests for the greetd client: wire shape and scripted-socket conversations.

use super::*;
use std::os::unix::net::UnixListener;
use std::thread;

/// A scripted greetd server on a throwaway socket: one line in, one out.
fn scripted_server(script: Vec<GreetdResponse>) -> (String, thread::JoinHandle<()>) {
    let path = std::env::temp_dir().join(format!(
        "riode-greetd-test-{}-{:?}",
        std::process::id(),
        thread::current().id()
    ));
    std::fs::remove_file(&path).ok();
    let listener = UnixListener::bind(&path).expect("bind");
    let handle = thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept");
        let mut reader = BufReader::new(stream.try_clone().expect("clone"));
        for response in script {
            let mut line = String::new();
            reader.read_line(&mut line).expect("read request");
            let _request: GreetdRequest = serde_json::from_str(&line).expect("request");
            // the echo stub answers StartSession with Success
            let reply = response;
            let mut out = serde_json::to_string(&reply).expect("reply");
            out.push('\n');
            (&stream).write_all(out.as_bytes()).expect("write");
        }
    });
    (path.to_string_lossy().into_owned(), handle)
}

/// The gate for D10: an unrecognized message type is a *secret*, because the other guess renders a
/// password prompt with echo on, and a frame that omits the type is not interpreted at all.
#[test]
fn an_unknown_message_type_is_read_as_secret() {
    let response: GreetdResponse = serde_json::from_str(
        r#"{"type":"auth_message","auth_message":"Code:","auth_message_type":"one-time-code","auth_message_error":false}"#,
    )
    .expect("greetd auth message");
    let GreetdResponse::AuthMessage {
        auth_message_type, ..
    } = response
    else {
        panic!("expected auth message");
    };
    assert_eq!(auth_message_type, GreetdMessageType::Unknown);
    assert!(
        auth_message_type.is_secret(),
        "an unknown prompt is never echoed"
    );

    let missing: Result<GreetdResponse, _> = serde_json::from_str(
        r#"{"type":"auth_message","auth_message":"Password:","auth_message_error":false}"#,
    );
    assert!(missing.is_err(), "no message type is not a visible prompt");

    assert!(!GreetdMessageType::Visible.is_secret());
    assert!(!GreetdMessageType::Info.is_secret());
    assert!(GreetdMessageType::Secret.is_secret());
}

#[test]
fn requests_serialise_the_greetd_shape() {
    assert_eq!(
        serde_json::to_string(&GreetdRequest::CreateSession {
            username: "test-user".into()
        })
        .unwrap(),
        r#"{"type":"create_session","username":"test-user"}"#
    );
}

#[test]
fn a_secret_message_yields_the_answer_and_start() {
    let (path, server) = scripted_server(vec![
        GreetdResponse::AuthMessage {
            auth_message: "Password: ".into(),
            auth_message_type: GreetdMessageType::Secret,
            auth_message_error: false,
        },
        GreetdResponse::Success, // authenticated: start the session
        GreetdResponse::Success, // session started
    ]);
    let step = run_auth()
        .socket(&path)
        .username("test-user")
        .cmd(&["rio-shell".to_string()])
        .answers(|_secret| Some("test-password".into()))
        .timeout(Duration::from_secs(5))
        .call();
    server.join().expect("server");
    assert_eq!(step, GreetdStep::Authenticated);
    std::fs::remove_file(&path).ok();
}

#[test]
fn an_error_reply_surfaces_the_description() {
    let (path, server) = scripted_server(vec![GreetdResponse::Error {
        error_type: "auth_error".into(),
        description: "Authentication failed".into(),
    }]);
    let step = run_auth()
        .socket(&path)
        .username("test-user")
        .cmd(&[])
        .answers(|_secret| Some("wrong".into()))
        .timeout(Duration::from_secs(5))
        .call();
    server.join().expect("server");
    assert_eq!(step, GreetdStep::Failed("Authentication failed".into()));
    std::fs::remove_file(&path).ok();
}

#[test]
fn auth_message_error_is_decoded_and_returned_to_the_greeter() {
    let response: GreetdResponse = serde_json::from_str(
        r#"{"type":"auth_message","auth_message":"Wrong password","auth_message_type":"info","auth_message_error":true}"#,
    )
    .expect("greetd auth message");
    let GreetdResponse::AuthMessage {
        auth_message_error, ..
    } = response
    else {
        panic!("expected auth message");
    };
    assert!(auth_message_error);

    let (path, server) = scripted_server(vec![GreetdResponse::AuthMessage {
        auth_message: "Wrong password".into(),
        auth_message_type: GreetdMessageType::Info,
        auth_message_error: true,
    }]);
    let step = run_auth()
        .socket(&path)
        .username("test-user")
        .cmd(&[])
        .answers(|_| panic!("error message is not a prompt"))
        .timeout(Duration::from_secs(5))
        .call();
    server.join().expect("server");
    assert_eq!(
        step,
        GreetdStep::Message {
            message: "Wrong password".into(),
            secret: false,
            error: true,
        }
    );
    std::fs::remove_file(&path).ok();
}

#[test]
fn cancelling_the_answer_ends_the_conversation() {
    let (path, server) = scripted_server(vec![GreetdResponse::AuthMessage {
        auth_message: "Password: ".into(),
        auth_message_type: GreetdMessageType::Secret,
        auth_message_error: false,
    }]);
    let step = run_auth()
        .socket(&path)
        .username("test-user")
        .cmd(&[])
        .answers(|_secret| None)
        .timeout(Duration::from_secs(5))
        .call();
    server.join().expect("server");
    assert_eq!(step, GreetdStep::Failed("cancelled".into()));
    std::fs::remove_file(&path).ok();
}
