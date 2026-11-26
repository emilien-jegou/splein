// Responsibility: Runs the configured riode-lint policy for the Riode workspace.

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("riode-project-lint lives at <repo>/crates/riode-project-lint")
        .to_path_buf();
    ExitCode::from(riode_lint::cli::run(root, "riode-project-lint.toml"))
}
