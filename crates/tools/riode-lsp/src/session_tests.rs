// Responsibility: The session a server test drives — one workspace, one open document, requests through the transport's own door.

use serde_json::json;

use super::Server;

/// The session a test drives: one document opened, and requests answered through the same door the
/// transport uses.
pub(crate) struct Session {
    pub(crate) server: Server,
}

impl Session {
    pub(crate) fn new(text: &str) -> Self {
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

    /// A session in a workspace whose `target/riode/vocabulary.json` the caller wrote first.
    pub(crate) fn in_workspace(workspace: &std::path::Path, text: &str) -> Self {
        let mut server = Server::new();
        let root = format!("file://{}", workspace.display());
        server.handle(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "capabilities": {}, "rootUri": root },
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
    pub(crate) fn complete_at(&mut self, text: &str) -> Vec<String> {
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
    pub(crate) fn hover_at(&mut self, text: &str) -> Option<String> {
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

    pub(crate) fn rewrite(&mut self, text: &str) {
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
pub(crate) fn line_and_character(text: &str) -> (u64, u64) {
    let offset = text.find('|').expect("the marker is in the text");
    let before = &text[..offset];
    let line = before.matches('\n').count() as u64;
    let column = before.rsplit('\n').next().unwrap_or_default();
    (line, column.encode_utf16().count() as u64)
}

/// A scratch workspace, unique to one test.
pub(crate) fn scratch(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("riode-lsp-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&path).expect("a scratch directory");
    path
}

/// Writes `text` to the workspace's default artifact path.
pub(crate) fn write_artifact(workspace: &std::path::Path, text: &str) {
    let path = crate::overlay::default_path(workspace);
    std::fs::create_dir_all(path.parent().expect("a target directory")).expect("the directory");
    std::fs::write(&path, text).expect("the artifact");
}
