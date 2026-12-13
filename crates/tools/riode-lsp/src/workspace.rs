// Responsibility: What a client said about its workspace — the root, the artifact paths, and the URI decoding that gets there.

//! The server's only source of workspace facts, and the only place a URI becomes a path.
//!
//! A language server is started either on a workspace or on nothing, and everything it learns about
//! the workspace arrives in `initialize`. This module reads that one document and answers the two
//! questions the vocabulary asks: where the root is, and which artifact files to read. A client that
//! sent neither answers "nowhere", which is the DSL-only editor rather than an error — declaring
//! components is opting in.

use std::path::PathBuf;

use serde_json::Value;

/// The workspace root a client sent, as a path.
///
/// `workspaceFolders` first — it is what a modern client sends — then the deprecated single `rootUri`.
pub(crate) fn root(params: &Value) -> Option<PathBuf> {
    let folders = params
        .get("workspaceFolders")
        .and_then(Value::as_array)
        .and_then(|folders| folders.first())
        .and_then(|folder| folder.get("uri"))
        .and_then(Value::as_str);
    folders
        .or_else(|| params.get("rootUri").and_then(Value::as_str))
        .and_then(path_of)
}

/// The artifact paths a client named in `initializationOptions.vocabulary`, if it named any.
///
/// `None` is "the client said nothing" rather than "the list is empty": an empty list is a workspace
/// that declares no components, which is a different statement from looking in the default place.
pub(crate) fn named_artifacts(params: &Value) -> Option<Vec<PathBuf>> {
    params
        .get("initializationOptions")
        .and_then(|options| options.get("vocabulary"))
        .and_then(Value::as_array)
        .map(|paths| {
            paths
                .iter()
                .filter_map(Value::as_str)
                .filter_map(path_of)
                .collect()
        })
}

/// The filesystem path a `file://` URI names, or `None` for a URI this server does not read.
///
/// Only the scheme a client uses for a local workspace is decoded: a remote or virtual document has
/// no `target/` to look in, and guessing one would put the vocabulary somewhere nobody can find it.
pub(crate) fn path_of(uri: &str) -> Option<PathBuf> {
    let path = uri.strip_prefix("file://")?;
    Some(PathBuf::from(percent_decoded(path)))
}

/// A URI path with its percent escapes decoded — enough of RFC 3986 for a filesystem path.
///
/// A `%20` in a directory name is not a hypothetical: it is every project under a folder with a space
/// in it, and a server that read `/home/me/My%20App` as a literal path would silently declare
/// nothing.
fn percent_decoded(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or_default();
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
#[path = "workspace_tests.rs"]
mod workspace_tests;
