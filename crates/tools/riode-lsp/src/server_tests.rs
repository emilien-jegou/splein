// Responsibility: Proof that a whole editing session — initialize, open, complete, hover — is answered.

use serde_json::{json, Value};

use super::Server;

/// The session a test drives: one document opened, and requests answered through the same door the
/// transport uses.
struct Session {
    server: Server,
}

impl Session {
    fn new(text: &str) -> Self {
        let mut server = Server::new();
        server.handle(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "capabilities": {} },
        }));
        server.handle(&json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": { "textDocument": {
                "uri": "file:///app/src/page.rs",
                "languageId": "rust",
                "version": 1,
                "text": text,
            }},
        }));
        Self { server }
    }

    /// Asks for completion at the marker `|` in the document, and answers the labels.
    fn complete_at(&mut self, text: &str) -> Vec<String> {
        self.rewrite(text);
        let (line, character) = line_and_character(text);
        let reply = self
            .server
            .handle(&json!({
                "jsonrpc": "2.0", "id": 2, "method": "textDocument/completion",
                "params": {
                    "textDocument": { "uri": "file:///app/src/page.rs" },
                    "position": { "line": line, "character": character },
                },
            }))
            .expect("a request is answered");
        reply["result"]["items"]
            .as_array()
            .expect("a list")
            .iter()
            .filter_map(|item| item["label"].as_str().map(str::to_string))
            .collect()
    }

    /// Asks for hover at the marker, and answers the card.
    fn hover_at(&mut self, text: &str) -> Option<String> {
        self.rewrite(text);
        let (line, character) = line_and_character(text);
        let reply = self
            .server
            .handle(&json!({
                "jsonrpc": "2.0", "id": 3, "method": "textDocument/hover",
                "params": {
                    "textDocument": { "uri": "file:///app/src/page.rs" },
                    "position": { "line": line, "character": character },
                },
            }))
            .expect("a request is answered");
        reply["result"]["contents"]["value"]
            .as_str()
            .map(str::to_string)
    }

    fn rewrite(&mut self, text: &str) {
        self.server.handle(&json!({
            "jsonrpc": "2.0", "method": "textDocument/didChange",
            "params": {
                "textDocument": { "uri": "file:///app/src/page.rs", "version": 2 },
                "contentChanges": [{ "text": text.replace('|', "") }],
            },
        }));
    }
}

/// The line and UTF-16 character of the marker, in the text with no marker in it.
fn line_and_character(text: &str) -> (u64, u64) {
    let offset = text.find('|').expect("the marker is in the text");
    let before = &text[..offset];
    let line = before.matches('\n').count() as u64;
    let column = before.rsplit('\n').next().unwrap_or_default();
    (line, column.encode_utf16().count() as u64)
}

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
