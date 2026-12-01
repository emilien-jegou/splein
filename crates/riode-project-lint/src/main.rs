// Responsibility: Runs the configured riode-lint policy for the Riode workspace.

use std::path::Path;
use std::process::ExitCode;

use riode_lint::{Config, ForbiddenManifestDependency};

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("riode-project-lint lives at <repo>/crates/riode-project-lint")
        .to_path_buf();
    ExitCode::from(riode_lint::cli::run_with_base(
        root,
        "riode-project-lint.ron",
        riode_preset(),
    ))
}

/// The Riode workspace policy. The TOML file only carries deliberate overrides.
fn riode_preset() -> Config {
    Config {
        roots: vec![
            "crates".into(),
            "examples".into(),
            "bench".into(),
            "plugins".into(),
        ],
        skip_dirs: vec![
            "target".into(),
            "node_modules".into(),
            "keep_dont_delete".into(),
            "maio".into(),
            "rstml".into(),
            ".git".into(),
        ],
        max_code_lines: 250,
        header_prefixes: vec![
            "// Responsibility:".into(),
            "// Single responsibility:".into(),
        ],
        allow_module_doc: true,
        baseline: "scripts/riode-project-lint-baseline.txt".into(),
        clippy_baseline: "scripts/riode-project-lint-clippy-baseline.json".into(),
        forbidden_manifest_dependencies: [
            ("crates/core/riode-primitives/Cargo.toml", "riode-elements"),
            ("crates/core/riode-core/Cargo.toml", "maio-core"),
            ("crates/core/riode-elements/Cargo.toml", "maio"),
            ("crates/core/riode-elements/Cargo.toml", "maio-core"),
            ("crates/core/riode-elements/Cargo.toml", "maio-compiler"),
            ("crates/core/riode-elements/Cargo.toml", "image"),
        ]
        .into_iter()
        .map(|(manifest, dependency)| ForbiddenManifestDependency {
            manifest: manifest.into(),
            dependency: dependency.into(),
        })
        .collect(),
    }
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;
