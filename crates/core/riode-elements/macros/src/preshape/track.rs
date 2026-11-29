// Responsibility: Declaring asset files and the workspace journal as build dependencies of the expanding crate.

use std::path::Path;

/// Register the files a bake read from, plus the journal it wrote to.
///
/// This replaces the `include_bytes!` anchor the macros used to emit. That
/// trick only tracked files that already existed and polluted the expansion
/// with a statement nobody meant; `tracked::path` is the compiler's own hook for
/// "this expansion depended on that file", and it survives into cargo's
/// fingerprint either way.
pub(crate) fn track_dependencies(paths: &[&Path]) {
    // Reading the variable is the point: the value is what cargo watches.
    let _manifest_dir = proc_macro::tracked::env_var("CARGO_MANIFEST_DIR");
    for path in paths {
        proc_macro::tracked::path(path);
    }
}

/// Track a source that does not exist yet, so creating it rebuilds the crate
/// instead of leaving a placeholder baked into the binary forever.
pub(crate) fn track_intended(path: &Path) {
    let _manifest_dir = proc_macro::tracked::env_var("CARGO_MANIFEST_DIR");
    proc_macro::tracked::path(path);
}
