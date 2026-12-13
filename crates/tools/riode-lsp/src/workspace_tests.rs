// Responsibility: Proof that a client's workspace facts — the root, the named artifacts, the URI escapes — are read as sent.

use std::path::PathBuf;

use serde_json::json;

use super::{named_artifacts, path_of, root};

/// The modern shape wins: `workspaceFolders` is what a client sends now, and `rootUri` is deprecated.
#[test]
fn the_root_comes_from_the_workspace_folders_first() {
    let params = json!({
        "rootUri": "file:///old",
        "workspaceFolders": [{ "uri": "file:///new", "name": "app" }],
    });
    assert_eq!(root(&params), Some(PathBuf::from("/new")));
    let legacy = json!({ "rootUri": "file:///old" });
    assert_eq!(root(&legacy), Some(PathBuf::from("/old")));
}

/// A client that sent no workspace answers "nowhere" rather than a guess: there is no `target/` to
/// look in, and inventing one would put the vocabulary where nobody looks.
#[test]
fn a_client_with_no_workspace_has_no_root() {
    assert_eq!(root(&json!({ "capabilities": {} })), None);
    assert_eq!(root(&json!({ "rootUri": "untitled:Untitled-1" })), None);
}

/// A path a client percent-escaped is decoded: a project under a directory with a space in it is not
/// a hypothetical, and reading `/My%20App` literally would silently declare nothing.
#[test]
fn a_percent_escaped_workspace_path_is_decoded() {
    assert_eq!(
        path_of("file:///home/me/My%20App"),
        Some(PathBuf::from("/home/me/My App"))
    );
    assert_eq!(path_of("untitled:Untitled-1"), None);
}

/// A named list replaces the default lookup, and an empty one declares no components without falling
/// back — otherwise "this workspace has none" and "look in the usual place" would be one instruction.
#[test]
fn named_artifacts_replace_the_default_lookup() {
    let named = json!({
        "initializationOptions": { "vocabulary": ["file:///a/vocabulary.json"] },
    });
    assert_eq!(
        named_artifacts(&named),
        Some(vec![PathBuf::from("/a/vocabulary.json")])
    );
    let empty = json!({ "initializationOptions": { "vocabulary": [] } });
    assert_eq!(named_artifacts(&empty), Some(Vec::new()));
    let silent = json!({ "capabilities": {} });
    assert_eq!(named_artifacts(&silent), None);
}
