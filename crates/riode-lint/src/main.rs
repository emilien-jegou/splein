// Responsibility: Standalone riode-lint binary, configured by `riode-lint.toml`.

use std::process::ExitCode;

fn main() -> ExitCode {
    let root = std::env::current_dir().unwrap_or_else(|error| {
        eprintln!("riode-lint: cannot resolve current directory: {error}");
        std::process::exit(2);
    });
    ExitCode::from(riode_lint::cli::run(root, "riode-lint.toml"))
}
