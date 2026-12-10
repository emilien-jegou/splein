// Responsibility: Probes for the hot-reload handshake's build fingerprint — that it is derived from
// the image's own source tree, so a vtable change no `size_of` can see still moves it.

use super::build_fingerprint;
use super::core_source_digest;

include!("../../build_support/core_source_digest.rs");

/// A09: the fingerprint is a same-build check, and the part that makes it one is the source digest.
///
/// The defect the audit filed was symmetry: both images computed the number from their own copy of
/// one expression, so an inserted `ElementNode` method — which moves every vtable slot after it and
/// changes no size or alignment — moved nothing. Every input is moved here one at a time, and the
/// source digest is the input that is derived from the image rather than from a shared type.
#[test]
fn every_input_moves_the_fingerprint_alone() {
    let base = build_fingerprint(1, 0x1234_5678_9abc_def0, "rustc 1.0");
    assert_ne!(base, build_fingerprint(2, 0x1234_5678_9abc_def0, "rustc 1.0"));
    assert_ne!(base, build_fingerprint(1, 0x1234_5678_9abc_def1, "rustc 1.0"));
    assert_ne!(base, build_fingerprint(1, 0x1234_5678_9abc_def0, "rustc 2.0"));
    assert_eq!(base, build_fingerprint(1, 0x1234_5678_9abc_def0, "rustc 1.0"));
}

/// The compiled image carries a digest, and it is the digest of the tree it was built from.
///
/// A zero would mean `build.rs` never ran or silently degraded, and a fingerprint folded from a
/// constant zero is the sentinel A09 warns about: it would be equal on both sides no matter what
/// either image contains. The crate's own `src/` is hashed here, so if the build script's input and
/// this test's input ever diverge, this fails instead of the handshake passing.
#[test]
fn the_compiled_digest_is_the_digest_of_this_tree() {
    let tree = digest_of_tree(std::path::Path::new("src"))
        .expect("the crate's own src/ tree must be readable");
    assert_ne!(core_source_digest(), 0, "the digest came from nothing");
    assert_eq!(
        core_source_digest(),
        tree,
        "the handshake's digest is not the digest of the source this image has"
    );
}

/// A method added to `ElementNode` is a different tree, so a different digest: the walk covers
/// content, not just names, and it covers files the top level does not mention.
#[test]
fn a_changed_file_changes_the_digest() {
    let root = std::env::temp_dir().join(format!("riode-digest-{}", std::process::id()));
    let nested = root.join("dsl");
    std::fs::create_dir_all(&nested).expect("temp tree");
    std::fs::write(nested.join("element.rs"), "pub trait ElementNode {\n    fn key(&self);\n}\n")
        .expect("write");
    let before = digest_of_tree(&root).expect("a tree with one file hashes");

    std::fs::write(
        nested.join("element.rs"),
        "pub trait ElementNode {\n    fn presence_mode(&self);\n    fn key(&self);\n}\n",
    )
    .expect("write");
    let after = digest_of_tree(&root).expect("a tree with one file hashes");
    assert_ne!(before, after, "a reordered or inserted slot must move the digest");

    // Line endings are the checkout's, not the code's: the same file with CRLF is the same code.
    std::fs::write(
        nested.join("element.rs"),
        "pub trait ElementNode {\r\n    fn presence_mode(&self);\r\n    fn key(&self);\r\n}\r\n",
    )
    .expect("write");
    assert_eq!(after, digest_of_tree(&root).expect("hashes"), "CRLF moved it");

    // Moving a file is a different tree even when no byte of any file changed.
    std::fs::rename(nested.join("element.rs"), root.join("element.rs")).expect("move");
    assert_ne!(after, digest_of_tree(&root).expect("hashes"), "a move moved nothing");

    std::fs::remove_dir_all(&root).ok();
}

/// An unreadable tree answers `None` rather than a digest over the part it managed to read.
///
/// A partial hash is the failure mode that matters: it would look like a check, be stable across
/// builds that differ, and pass the handshake.
#[test]
fn an_empty_tree_is_not_a_digest() {
    let root = std::env::temp_dir().join(format!("riode-empty-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp tree");
    assert_eq!(digest_of_tree(&root), None, "no files must not be a value");
    assert_eq!(
        digest_of_tree(&root.join("does-not-exist")),
        None,
        "a missing tree must not be a value"
    );
    std::fs::remove_dir_all(&root).ok();
}
