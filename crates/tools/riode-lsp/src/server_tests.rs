// Responsibility: Proof that a whole editing session — initialize, open, complete, hover — is answered.

use serde_json::{json, Value};

use super::session_tests::{scratch, write_artifact, Session};
use super::Server;

/// A `view!` body at a tag position completes the vocabulary's tags.
#[test]
fn completion_answers_a_tag_position() {
    let mut session = Session::new("");
    let tags = session.complete_at("view! {\n    <co|\n}\n");
    assert!(tags.contains(&"col".to_string()), "{tags:?}");
}

/// Inside an element, the attributes of that tag — the case the whole server exists for.
#[test]
fn completion_answers_an_attribute_position() {
    let mut session = Session::new("");
    let attributes = session.complete_at("view! {\n    <row |\n}\n");
    assert!(attributes.contains(&"gap".to_string()), "{attributes:?}");
    assert!(attributes.contains(&"cols".to_string()));
}

/// Hover explains what is under the cursor.
#[test]
fn hover_answers_a_property() {
    let mut session = Session::new("");
    let card = session
        .hover_at("view! {\n    <row gap|\n}\n")
        .expect("a card");
    assert!(card.contains("gap"), "{card}");
}

/// A request naming a document nobody opened is answered with an empty list, not an error and not a
/// panic: a client that races an open should see no menu, not a dead session.
#[test]
fn a_request_for_an_unopened_document_is_answered_empty() {
    let mut server = Server::new();
    let reply = server
        .handle(&json!({
            "jsonrpc": "2.0", "id": 9, "method": "textDocument/completion",
            "params": {
                "textDocument": { "uri": "file:///nowhere.rs" },
                "position": { "line": 0, "character": 0 },
            },
        }))
        .expect("answered");
    assert_eq!(reply["result"]["items"].as_array().map(Vec::len), Some(0));
}

/// The capabilities say what the server can do, and a notification is not answered.
#[test]
fn initialize_advertises_completion_and_hover() {
    let mut server = Server::new();
    let reply = server
        .handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }))
        .expect("answered");
    let capabilities = &reply["result"]["capabilities"];
    assert_eq!(capabilities["textDocumentSync"], json!(1));
    assert!(capabilities["completionProvider"].is_object());
    assert_eq!(capabilities["hoverProvider"], json!(true));
    assert!(server
        .handle(&json!({ "jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {} }))
        .is_none());
}

/// An unknown method is answered with null rather than dropped: the protocol requires a reply to a
/// request, and a client waiting on one blocks forever otherwise.
#[test]
fn an_unknown_request_is_answered_null() {
    let mut server = Server::new();
    let reply = Value::from(
        server
            .handle(&json!({ "jsonrpc": "2.0", "id": 7, "method": "textDocument/formatting" }))
            .expect("answered"),
    );
    assert_eq!(reply["id"], json!(7));
    assert_eq!(reply["result"], Value::Null);
}

/// The diagnostics the server published for the open document, after a change to `text`.
fn published(server: &mut Server, text: &str) -> Vec<Value> {
    // Whatever the open already said is not this change's answer.
    let _ = server.drain();
    server.handle(&json!({
        "jsonrpc": "2.0", "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": "file:///app/src/page.rs", "version": 2 },
            "contentChanges": [{ "text": text }],
        },
    }));
    let drained = server.drain();
    assert_eq!(drained.len(), 1, "one report per change: {drained:?}");
    assert_eq!(drained[0]["method"], "textDocument/publishDiagnostics");
    drained[0]["params"]["diagnostics"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

#[test]
fn a_change_publishes_the_diagnostics_it_has() {
    let mut session = Session::new("view! { <g /> }");
    let found = published(&mut session.server, "view! { <roww gap=8 /> }");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0]["severity"], 1, "an error, not a hint");
    assert_eq!(found[0]["source"], "riode");
    let range = &found[0]["range"];
    assert_eq!(range["start"]["line"], 0, "the range names the line it is on");
    assert_eq!(range["start"]["character"], 9, "and starts at the name");
    assert_eq!(range["end"]["character"], 13, "and ends past it");
}

#[test]
fn a_fixed_document_publishes_an_empty_report_rather_than_nothing() {
    // Silence would leave the squiggle in the editor for ever: a problem that is gone has to be
    // withdrawn.
    let mut session = Server::new();
    session.handle(&json!({
        "jsonrpc": "2.0", "method": "textDocument/didOpen",
        "params": { "textDocument": {
            "uri": "file:///app/src/page.rs", "languageId": "rust", "version": 1,
            "text": "view! { <roww /> }",
        }},
    }));
    let on_open = session.drain();
    assert_eq!(on_open.len(), 1, "opening a document reports on it: {on_open:?}");
    assert_eq!(on_open[0]["params"]["diagnostics"].as_array().map(Vec::len), Some(1));

    let found = published(&mut session, "view! { <row /> }");
    assert!(found.is_empty(), "the fix withdrew the report: {found:?}");
}

#[test]
fn closing_a_document_withdraws_its_report() {
    let mut session = Session::new("view! { <roww /> }");
    let _ = session.server.drain();
    session.server.handle(&json!({
        "jsonrpc": "2.0", "method": "textDocument/didClose",
        "params": { "textDocument": { "uri": "file:///app/src/page.rs" } },
    }));
    let drained = session.server.drain();
    assert_eq!(drained.len(), 1, "{drained:?}");
    assert_eq!(
        drained[0]["params"]["diagnostics"].as_array().map(Vec::len),
        Some(0),
        "a closed document has no problems to report"
    );
}

/// A workspace that declares its own components completes them, arguments included — the whole point
/// of the artifact: an editor cannot link an app's `#[component]` rows.
#[test]
fn a_workspace_artifact_declares_its_components() {
    let workspace = scratch("declares");
    write_artifact(&workspace, r#"{ "components": [{ "tag": "Card", "arguments": [
        { "name": "title", "type": "String", "required": true },
        { "name": "children", "type": "Vec<Element>", "children": true }
    ] }] }"#);
    let mut session = Session::in_workspace(&workspace, "<Ca| />");

    let tags = session.complete_at("<Ca| />");
    assert!(tags.contains(&"Card".to_string()), "no `<Card>` in {tags:?}");

    let arguments = session.complete_at("<Card ti| />");
    assert!(
        arguments.contains(&"title".to_string()),
        "no `title` argument in {arguments:?}"
    );
    assert!(
        !arguments.contains(&"children".to_string()),
        "the children slot is not an attribute"
    );
    std::fs::remove_dir_all(&workspace).ok();
}

/// A change to the artifact is picked up: a component the workspace added completes without a
/// restart, and one it removed stops completing.
#[test]
fn a_watched_change_rebuilds_the_vocabulary() {
    let workspace = scratch("rebuild");
    write_artifact(&workspace, r#"{ "components": [] }"#);
    let mut session = Session::in_workspace(&workspace, "<Ca| />");
    assert!(!session.complete_at("<Ca| />").contains(&"Card".to_string()));

    write_artifact(
        &workspace,
        r#"{ "components": [{ "tag": "Card", "arguments": [] }] }"#,
    );
    session.server.handle(&json!({
        "jsonrpc": "2.0", "method": "workspace/didChangeWatchedFiles",
        "params": { "changes": [{ "uri": "file:///app/target/riode/vocabulary.json", "type": 2 }] },
    }));
    assert!(
        session.complete_at("<Ca| />").contains(&"Card".to_string()),
        "the rebuilt vocabulary kept the old rows"
    );
    std::fs::remove_dir_all(&workspace).ok();
}

/// The whole way round: a value position answers with the grammar's words, in the shape the protocol
/// wants (a value kind), and hovering there explains the attribute and its words.
#[test]
fn a_value_position_is_answered_end_to_end() {
    let mut session = Session::new("");
    let words = session.complete_at("view! { <row cols=\"fi|\" /> }\n");
    assert!(words.contains(&"fill".to_string()), "{words:?}");
    let card = session
        .hover_at("view! { <row cols=\"fi|\" /> }\n")
        .expect("a card for a value");
    assert!(card.contains("cols=\"…\""), "{card}");
    assert!(card.contains("One of:"), "{card}");
}
