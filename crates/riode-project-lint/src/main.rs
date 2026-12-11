// Responsibility: Runs the configured riode-lint policy for the Riode workspace.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use riode_lint::{Config, ForbiddenManifestDependency};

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
            "rsx".into(),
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
        // The boundary is core's, not the vocabulary's: `riode-primitives` owns the `<img>` tag and
        // therefore its loader and its Maio processor, while core must never decode a picture or
        // link the asset pipeline (C11).
        forbidden_manifest_dependencies: [
            ("crates/core/riode-core/Cargo.toml", "maio"),
            ("crates/core/riode-core/Cargo.toml", "maio-core"),
            ("crates/core/riode-core/Cargo.toml", "maio-compiler"),
            ("crates/core/riode-core/Cargo.toml", "image"),
        ]
        .into_iter()
        .map(|(manifest, dependency)| ForbiddenManifestDependency {
            manifest: manifest.into(),
            dependency: dependency.into(),
        })
        .collect(),
        // The facade is where the tree promises `--no-default-features`, so its subtree is where
        // that promise is checked: one internal edge that leaves `default-features` on re-enables
        // for the whole build what the caller turned off. See `roadmap/audit.md` A18.
        feature_opt_out_roots: vec!["crates/core/riode-facade/Cargo.toml".into()],
        // Empty here: the panic allow-list is policy, so it lives in the RON file
        // next to the reason for each entry.
        panic_allow: Vec::new(),
        // Demos and dev tools: a panic there is the developer's own terminal.
        // The rule's scope, expressed where the layout is — not inside riode-lint.
        panic_skip: vec!["examples".into(), "bench".into(), "plugins".into()],
        // Empty here too: a crate names itself in the RON file once it has
        // finished migrating, which makes the ratchet a project decision.
        practice_deny: Vec::new(),
        // Empty here: which modules are backend-neutral is a project fact, so it
        // lives in the RON file beside the reason (it names the three core
        // modules the Zero-GPU contract is about).
        neutral_roots: Vec::new(),
        // The only rule whose subject is the tests themselves: an assertion that
        // cannot fail is a gate that reads as evidence, and it hides nothing in a
        // fixture but everything in a regression test (`roadmap/lint-guidelines.md`).
        scan_tests: vec!["vacuous-assertion".into()],
    }
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;
