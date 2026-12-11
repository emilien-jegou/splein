// Responsibility: Runs the configured riode-lint policy for the Riode workspace.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(root) = project_root() else {
        eprintln!("riode-project-lint: cannot determine the tree to lint");
        eprintln!("riode-project-lint: run it from inside the workspace, or set RIODE_LINT_ROOT");
        return ExitCode::from(2);
    };
    ExitCode::from(riode_lint::cli::run_with_base(
        root,
        "riode-project-lint.ron",
        riode_preset(),
    ))
}

/// The tree to lint: `RIODE_LINT_ROOT`, else the nearest ancestor of the working
/// directory that declares a Cargo workspace, else the working directory.
///
/// Deliberately not `env!("CARGO_MANIFEST_DIR")`: that is the build machine's
/// source path baked in at compile time, so an installed binary would lint the
/// developer's checkout — or a registry cache — instead of the tree it runs in.
fn project_root() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("RIODE_LINT_ROOT") {
        return Some(PathBuf::from(explicit));
    }
    let start = std::env::current_dir().ok()?;
    Some(
        start
            .ancestors()
            .find(|dir| declares_workspace(dir))
            .unwrap_or(&start)
            .to_path_buf(),
    )
}

/// Whether `dir` holds a manifest whose `[workspace]` table is not just a comment.
fn declares_workspace(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("Cargo.toml")).is_ok_and(|text| {
        text.lines().any(|line| {
            let line = line.trim();
            line == "[workspace]" || line.starts_with("[workspace.")
        })
    })
}

mod preset;

use preset::riode_preset;

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;
