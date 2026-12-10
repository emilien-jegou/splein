// Responsibility: Hash a source tree of Rust files so the hot-reload handshake can tell whether the
// host and the dylib were built from the same `riode-core`.
//
// Shared by `include!` between `build.rs`, which folds it into `RIODE_CORE_SOURCE_DIGEST`, and the
// probes, which re-derive it over a temporary tree to prove the walk is not a stub. It is not a
// module of the crate: both callers get the same parser, so the number the build emits and the
// number a test asserts are the same number.
//
// Why a source digest at all: A09's finding is that the fingerprint cannot see an ABI change,
// because both images compute it from *their own* copy of the same type expression — a method
// inserted into `ElementNode` moves every vtable slot after it and moves `size_of::<Element>()` by
// nothing, so the two images agree about a layout they disagree about. A digest of the source that
// generates both the vtable and the layouts does not have that property: each image hashes *its own*
// source, so any difference shows up, and the check fails closed. It deliberately does not try to
// say *which* slot moved; it says the two images are not the same build, which is the only claim a
// handshake can make honestly.

use std::path::Path;

/// FNV-1a offset basis.
const FNV_OFFSET: u64 = 0xcbf29ce484222325;
/// FNV-1a prime.
const FNV_PRIME: u64 = 0x100000001b3;

/// FNV-1a over a byte slice, insensitive to the checkout's line endings.
fn fold(h: u64, bytes: &[u8]) -> u64 {
    let mut h = h;
    for b in bytes {
        if *b == b'\r' {
            continue;
        }
        h ^= *b as u64;
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

/// Every `.rs` file under `dir`, depth first, sorted by path afterwards.
fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) -> Option<()> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries {
        let path = entry.ok()?.path();
        if path.is_dir() {
            rust_files(&path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    Some(())
}

/// The digest of every Rust file under `root`, or `None` if the tree cannot be read.
///
/// Paths are folded in as well as contents, so moving a file changes the digest; a file that cannot
/// be read yields `None` rather than a digest over the rest, because a partial hash would be a
/// number that looks like a check and is not one.
fn digest_of_tree(root: &Path) -> Option<u64> {
    let mut files = Vec::new();
    rust_files(root, &mut files)?;
    if files.is_empty() {
        return None;
    }
    files.sort();
    let mut h = FNV_OFFSET;
    for path in &files {
        let shown = path.to_string_lossy();
        h = fold(h, shown.as_bytes());
        h = fold(h, b"\0");
        h = fold(h, &std::fs::read(path).ok()?);
        h = fold(h, b"\0");
    }
    Some(h)
}
