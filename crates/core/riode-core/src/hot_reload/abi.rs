// Responsibility: Computes deterministic ABI fingerprints and validates runtime sentinels across dylib boundaries.

use crate::dsl::element::Element;
use std::mem::{align_of, size_of};

/// Manual protocol generation bumped on semantic breaking changes.
const COMPONENT_PROTO_GEN: u64 = 1;

/// FNV-1a offset basis.
pub(crate) const FNV_OFFSET: u64 = 0xcbf29ce484222325;

/// FNV-1a over one `u64`.
pub(crate) fn fold_u64(hash: u64, value: u64) -> u64 {
    let mut h = hash;
    for b in value.to_le_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// FNV-1a over a byte slice.
pub(crate) fn fold_bytes(hash: u64, bytes: &[u8]) -> u64 {
    let mut h = hash;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Toolchain identity reported by the compiler during build.
pub fn toolchain_id() -> &'static str {
    option_env!("RIODE_TOOLCHAIN_ID")
        .or(option_env!("AURORA_TOOLCHAIN_ID"))
        .unwrap_or("unknown-toolchain")
}

/// The digest of the `riode-core` source this image was compiled from, as `build.rs` saw it.
///
/// Zero is not a value the build script can emit — it fails rather than degrade — so a zero here
/// means this image was built by something other than `build.rs`, which is itself the skew the
/// handshake exists to catch.
pub fn core_source_digest() -> u64 {
    env!("RIODE_CORE_SOURCE_DIGEST").parse::<u64>().unwrap_or(0)
}

/// The build fingerprint both images fold into the code-swap handshake.
///
/// **What it is: a same-build check.** Both sides compute it from *their own* image, and the part
/// that makes that meaningful is [`core_source_digest`]: `size_of::<Element>()` and
/// `align_of::<Element>()` cannot see a trait method inserted mid-list — it moves every vtable slot
/// after it and nothing about `Element`'s own size — but the digest of the source that generates
/// both the vtable and the layouts does, because each image hashes its own tree.
///
/// **What it does not do: name the difference.** A refusal says the two images are not the same
/// build, not which slot moved. That is the honest limit of a handshake, and the reason the fix for
/// A09 is this digest rather than a census of shared types: symmetry, not coarseness, was the
/// defect. A checked-in manifest of field offsets or method names would reintroduce it in a second
/// costume, and a `#[repr(C)]` entry-point table — the other shape the audit considered — is a
/// design change to how the DSL passes elements, not a check.
///
/// It still catches the toolchain difference it always caught, which is the one skew that aborts
/// rather than misbehaves: two images built by different compilers disagree about unwinding and
/// calling conventions.
pub fn component_build_fingerprint() -> u64 {
    build_fingerprint(COMPONENT_PROTO_GEN, core_source_digest(), toolchain_id())
}

/// The fingerprint as a function of its inputs, so a probe can move one and watch it move.
fn build_fingerprint(proto_gen: u64, source_digest: u64, toolchain: &str) -> u64 {
    let mut h = FNV_OFFSET;
    h = fold_u64(h, proto_gen);
    h = fold_u64(h, source_digest);
    h = fold_u64(h, size_of::<Element>() as u64);
    h = fold_u64(h, align_of::<Element>() as u64);
    h = fold_bytes(h, toolchain.as_bytes());
    h
}

/// Dynamic linker scope sentinel symbol.
#[no_mangle]
pub extern "Rust" fn riode_runtime_sentinel() {}

/// Returns the host's memory address for the runtime sentinel.
pub fn host_sentinel_address() -> usize {
    riode_runtime_sentinel as *const () as usize
}

#[cfg(test)]
#[path = "abi_tests.rs"]
mod abi_tests;
