// Single responsibility: Expose the compiling toolchain's identity and this crate's source digest
// to the hot-reload ABI fingerprint.
//
// The component/remote loops execute dylib code across a `dlopen` boundary where Rust
// has no stable ABI: both images must come from the same toolchain or unwinds,
// layouts, and calling conventions silently disagree (today: SIGABRT). The fingerprint
// functions in `hot_reload` fold this string in, so skew fails the handshake with a
// message instead of aborting.
//
// The second value is the digest of every file under `src/` — the source that generates both the
// `dyn ElementNode` vtable and the layouts it passes. Unlike `size_of::<Element>()`, it is derived
// from *this* image's source rather than from a type expression both sides share, so a method
// inserted into the trait moves it (A09). It fails closed: an image built from different source is
// refused at load, and the handshake never claims to know which slot moved.

include!("build_support/core_source_digest.rs");

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=build_support/core_source_digest.rs");
    let digest = digest_of_tree(Path::new("src"))
        .expect("`src/` must be readable: the hot-reload handshake cannot be built without it");
    println!("cargo:rustc-env=RIODE_CORE_SOURCE_DIGEST={digest}");
    println!("cargo:rerun-if-env-changed=RUSTC");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let id = std::process::Command::new(&rustc)
        .arg("-vV")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown-toolchain".to_string());
    println!("cargo:rustc-env=RIODE_TOOLCHAIN_ID={id}");
    // P13: old name kept for one release so mixed-version hosts still handshake.
    println!("cargo:rustc-env=AURORA_TOOLCHAIN_ID={id}");
    // The banner's row: the fingerprint above is one line of everything `-vV` says,
    // which is the wrong shape to read. `--version` is the same first line a
    // developer would type, so the two can be compared by eye.
    let version = std::process::Command::new(&rustc)
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown toolchain".to_string());
    println!("cargo:rustc-env=RIODE_RUSTC_VERSION={version}");
}
