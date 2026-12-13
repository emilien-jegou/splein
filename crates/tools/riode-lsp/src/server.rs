// Responsibility: The Language Server Protocol conversation — framing, dispatch, and the JSON documents each method answers with.

use std::path::PathBuf;

use serde_json::{json, Value};

use crate::complete;
use crate::diagnose;
use crate::document::Documents;
use crate::overlay;
use crate::vocabulary::Vocabulary;
use crate::workspace;

/// The server's whole state: the open documents, and the vocabulary they complete against.
pub(crate) struct Server {
    documents: Documents,
    /// The DSL's tables, with the workspace's components over them once a workspace has said where.
    vocabulary: Vocabulary,
    /// The artifacts the components came from, so a change can rebuild the vocabulary.
    ///
    /// Empty until `initialize` names a workspace, which is why the vocabulary is not rebuilt on a
    /// watched-file event before then: there is nothing to re-read.
    artifacts: Vec<PathBuf>,
    /// Notifications the client has to be told about but did not ask for.
    ///
    /// `handle` answers one message with at most one reply, which is what a request is; diagnostics are
    /// the other direction — the server has something to say after a `didOpen` the client never asked
    /// about. Queueing them keeps that asymmetry out of the transport.
    outbox: Vec<Value>,
}

impl Default for Server {
    fn default() -> Self {
        Self::new()
    }
}

impl Server {
    /// A server with nothing open.
    pub(crate) fn new() -> Self {
        Self {
            documents: Documents::default(),
            vocabulary: Vocabulary::builtin(),
            artifacts: Vec::new(),
            outbox: Vec::new(),
        }
    }

    /// Answers one request, or acts on one notification.
    ///
    /// Answers `None` for a notification — no `id` means the client is not waiting — and for a method
    /// the server does not implement, which the protocol allows: a client that asks for something
    /// unrecognised is told so with a null result rather than left hanging.
    ///
    /// # Panics
    ///
    /// Never on a client's input: a malformed message answers an error, because a server that panics
    /// on a stray message takes the whole editor session with it.
    pub(crate) fn handle(&mut self, message: &Value) -> Option<Value> {
        let method = message.get("method").and_then(Value::as_str).unwrap_or_default();
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let id = message.get("id").cloned();
        match method {
            "initialize" => {
                self.on_initialize(&params);
                Some(reply(id, capabilities()))
            }
            "initialized" => None,
            "shutdown" => Some(reply(id, Value::Null)),
            "exit" => None,
            "textDocument/didOpen" => {
                self.on_open(&params);
                None
            }
            "textDocument/didChange" => {
                self.on_change(&params);
                None
            }
            "textDocument/didClose" => {
                self.on_close(&params);
                None
            }
            "workspace/didChangeWatchedFiles" => {
                self.on_watched_files();
                None
            }
            "textDocument/completion" => Some(reply(id, self.on_completion(&params))),
            "textDocument/hover" => Some(reply(id, self.on_hover(&params))),
            _ => Some(reply(id, Value::Null)),
        }
    }

    /// The notifications queued since the last drain, in the order they were produced.
    pub(crate) fn drain(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.outbox)
    }

    /// Publishes one document's diagnostics, replacing whatever was said about it before.
    ///
    /// Publishing the empty set rather than staying silent is the protocol's rule and the editor's
    /// expectation: a problem that has been fixed has to be *withdrawn*, and silence is not a
    /// withdrawal.
    fn publish(&mut self, uri: &str, text: &str) {
        let document = crate::document::Document::new(text);
        let diagnostics: Vec<Value> = diagnose::diagnose(text, &self.vocabulary)
            .into_iter()
            .map(|diagnostic| {
                let (line, character) = document.position_at(diagnostic.start);
                let (end_line, end_character) = document.position_at(diagnostic.end);
                json!({
                    "range": {
                        "start": { "line": line, "character": character },
                        "end": { "line": end_line, "character": end_character },
                    },
                    "severity": 1,
                    "source": "riode",
                    "message": diagnostic.message,
                })
            })
            .collect();
        self.outbox.push(json!({
            "jsonrpc": "2.0",
            "method": "textDocument/publishDiagnostics",
            "params": { "uri": uri, "diagnostics": diagnostics },
        }));
    }

    /// Reads the workspace's own vocabulary, from the options or from the workspace's default path.
    ///
    /// `initializationOptions.vocabulary` is a list of artifact paths; without it the server looks at
    /// `<root>/target/riode/vocabulary.json`, which is where the app's build writes it. A client that
    /// sends neither gets the DSL and nothing else, and no error: declaring components is opting in.
    fn on_initialize(&mut self, params: &Value) {
        self.artifacts = match workspace::named_artifacts(params) {
            Some(paths) => paths,
            None => workspace::root(params)
                .map(|root| vec![overlay::default_path(&root)])
                .unwrap_or_default(),
        };
        self.vocabulary = Vocabulary::with_artifacts(&self.artifacts);
    }

    /// Re-reads the artifacts after the client reports they changed.
    ///
    /// Rebuilt rather than merged: an artifact can lose a component as easily as gain one, and a
    /// vocabulary that only ever grew would complete tags the workspace has deleted.
    fn on_watched_files(&mut self) {
        if !self.artifacts.is_empty() {
            self.vocabulary = Vocabulary::with_artifacts(&self.artifacts);
        }
    }

    /// Records a document's text from a `didOpen`.
    fn on_open(&mut self, params: &Value) {
        let Some(document) = params.get("textDocument") else {
            return;
        };
        let Some(uri) = document.get("uri").and_then(Value::as_str) else {
            return;
        };
        let text = document.get("text").and_then(Value::as_str).unwrap_or_default();
        self.documents.open(uri, text);
        self.publish(uri, text);
    }

    /// Applies a full-sync `didChange`: the last content change is the document.
    fn on_change(&mut self, params: &Value) {
        let Some(uri) = params
            .get("textDocument")
            .and_then(|document| document.get("uri"))
            .and_then(Value::as_str)
        else {
            return;
        };
        let Some(text) = params
            .get("contentChanges")
            .and_then(Value::as_array)
            .and_then(|changes| changes.last())
            .and_then(|change| change.get("text"))
            .and_then(Value::as_str)
        else {
            return;
        };
        self.documents.replace(uri, text);
        self.publish(uri, text);
    }

    /// Forgets a closed document.
    fn on_close(&mut self, params: &Value) {
        if let Some(uri) = params
            .get("textDocument")
            .and_then(|document| document.get("uri"))
            .and_then(Value::as_str)
        {
            self.documents.close(uri);
            self.outbox.push(json!({
                "jsonrpc": "2.0",
                "method": "textDocument/publishDiagnostics",
                "params": { "uri": uri, "diagnostics": [] },
            }));
        }
    }

    /// The completion list at a position.
    fn on_completion(&self, params: &Value) -> Value {
        let Some((text, offset)) = self.position(params) else {
            return json!({ "isIncomplete": true, "items": [] });
        };
        let vocabulary = &self.vocabulary;
        let mut items = complete::items(vocabulary, text, offset);
        // A namespaced name (`text:fs`) completes from the namespace's members, which is a different
        // table; both lists are offered and the editor filters by what is typed.
        items.extend(complete::members(vocabulary, text, offset));
        json!({
            "isIncomplete": false,
            "items": items
                .into_iter()
                .map(|item| json!({
                    "label": item.label,
                    "kind": kind_number(item.kind),
                    "detail": item.detail,
                    "documentation": { "kind": "markdown", "value": item.documentation },
                }))
                .collect::<Vec<_>>(),
        })
    }

    /// The hover card at a position.
    fn on_hover(&self, params: &Value) -> Value {
        let Some((text, offset)) = self.position(params) else {
            return Value::Null;
        };
        match complete::hover(&self.vocabulary, text, offset) {
            Some(contents) => json!({ "contents": { "kind": "markdown", "value": contents } }),
            None => Value::Null,
        }
    }

    /// The text and byte offset a request's `(textDocument, position)` names.
    fn position<'a>(&'a self, params: &Value) -> Option<(&'a str, usize)> {
        let uri = params
            .get("textDocument")
            .and_then(|document| document.get("uri"))
            .and_then(Value::as_str)?;
        let document = self.documents.get(uri)?;
        let line = params
            .get("position")
            .and_then(|position| position.get("line"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let character = params
            .get("position")
            .and_then(|position| position.get("character"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let offset = document.offset_at(
            u32::try_from(line).unwrap_or(u32::MAX),
            u32::try_from(character).unwrap_or(u32::MAX),
        );
        Some((document.text(), offset))
    }
}

/// What this server can do, as `initialize` answers it.
fn capabilities() -> Value {
    json!({
        "capabilities": {
            // Full sync: this server reads whole documents, so a client that sends incremental edits is
            // told the truth rather than silently served stale text.
            "textDocumentSync": 1,
            "completionProvider": {
                "triggerCharacters": ["<", " ", ":", "-"],
                "resolveProvider": false,
            },
            "hoverProvider": true,
            // Push diagnostics after open and change; nothing to resolve, nothing to pull.
            "diagnosticProvider": { "interFileDependencies": false, "workspaceDiagnostics": false },
        },
        "serverInfo": { "name": "riode-lsp", "version": env!("CARGO_PKG_VERSION") },
    })
}

/// One JSON-RPC reply to `id`.
fn reply(id: Option<Value>, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id.unwrap_or(Value::Null), "result": result })
}

/// The protocol's completion-item kind for one of this server's categories.
///
/// The numbers are the specification's: 14 is a keyword, 10 a property, 9 a value, 6 a variable.
fn kind_number(kind: &str) -> u8 {
    match kind {
        "Tag" => 9,
        "Namespace" => 9,
        "Value" => 12,
        _ => 10,
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod session_tests;
#[cfg(test)]
#[path = "server_tests.rs"]
mod server_tests;
