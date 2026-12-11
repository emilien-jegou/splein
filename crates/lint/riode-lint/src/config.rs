// Responsibility: Loads and defaults riode-lint policy configuration.

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Policy knobs a consuming project supplies in `riode-lint.ron`.
#[derive(Clone, Debug, Deserialize)]
pub struct Config {
    #[serde(default = "roots")]
    pub roots: Vec<String>,
    #[serde(default = "skip_dirs")]
    pub skip_dirs: Vec<String>,
    #[serde(default = "max_code_lines")]
    pub max_code_lines: usize,
    /// Accepted first-line prefixes, e.g. `// Responsibility:`.
    #[serde(default)]
    pub header_prefixes: Vec<String>,
    #[serde(default = "allow_module_doc")]
    pub allow_module_doc: bool,
    #[serde(default = "baseline")]
    pub baseline: String,
    #[serde(default = "clippy_baseline")]
    pub clippy_baseline: String,
    #[serde(default)]
    pub forbidden_manifest_dependencies: Vec<ForbiddenManifestDependency>,
    /// Manifests whose dependency subtree must opt out of every dependency's defaults.
    ///
    /// A facade that promises `--no-default-features` means it. Feature unification is a union, so
    /// one internal edge that forgets `default-features = false` re-enables for the whole build what
    /// the caller turned off, and the manifest advertises a minimal build that is not minimal. This
    /// lists the manifests the promise is made in; the rule walks their subtrees over path edges and
    /// refuses a new one that forgets. See `roadmap/audit.md` A18.
    ///
    /// A dependency whose own `default` is empty is not an offence: nothing comes back through it.
    #[serde(default)]
    pub feature_opt_out_roots: Vec<String>,
    /// Paths (or directory prefixes) allowed to contain panic macros.
    ///
    /// This is the repository's panic policy as configuration: a file appears
    /// here only with a reason, and every other scanned file must not panic.
    /// See `roadmap/never-crash.md`.
    #[serde(default)]
    pub panic_allow: Vec<String>,
    /// Paths (or directory prefixes) the panic rule does not scan at all.
    ///
    /// Demos and dev tools belong here rather than in a hardcoded directory
    /// name: a panic in `examples/` is the developer's own terminal, not a
    /// user's window. Empty means "every scanned file is shipped code", which
    /// is the right default for a project whose `roots` already say so.
    #[serde(default)]
    pub panic_skip: Vec<String>,
    /// Paths (or directory prefixes) where a best-practice finding blocks.
    ///
    /// Practices warn by default and never fail the gate: a rule over a large
    /// tree either drowns or blocks, and a brand-new rule has no baseline to
    /// start from. A crate that has been migrated names itself here to keep it
    /// that way — the same ratchet, one crate at a time.
    #[serde(default)]
    pub practice_deny: Vec<String>,
    /// Paths (or directory prefixes) that are backend-neutral.
    ///
    /// A module here may not name a rasterizer: no `wgpu`, no swapchain, no bind group. This is the
    /// Zero-GPU contract as a check rather than as a review pass — core depends on no backend, and
    /// the way that stops being true is one convenient type name at a time.
    /// See `roadmap/architecture.md` guardrail (c).
    #[serde(default)]
    pub neutral_roots: Vec<String>,
    /// The owner folders a crate may live in, under `crates/`.
    ///
    /// A rung of the ladder is a folder, and the folder is what a reader uses to answer "who owns
    /// this?" before opening a manifest. Empty turns the rule off. See `roadmap/crate.md`.
    #[serde(default)]
    pub crate_owners: Vec<String>,
    /// The crate ladder, top rung first.
    ///
    /// An edge may point down this list and never up it: a backend reads the vocabulary, the
    /// vocabulary reads the engine, and the engine reads the grammars. A cycle across rungs is the
    /// failure mode, and it is invisible in a manifest a reader looks at one at a time.
    #[serde(default)]
    pub ladder: Vec<LadderRung>,
    /// The workspace's licence: what `license.workspace = true` resolves to. Empty turns the rule
    /// off, unless a family override below is configured.
    #[serde(default)]
    pub crate_license: String,
    /// Families whose licence is not the workspace's, and which therefore spell it out.
    #[serde(default)]
    pub license_overrides: Vec<LicenseOverride>,
    /// Crates a user installs by name, as exact directories (`crates/riode`).
    ///
    /// Read by `crate-description` only: every crate is published, so this no longer decides a flag.
    #[serde(default)]
    pub publish_crates: Vec<String>,
    /// Families whose members a user installs by name (`crates/toolkit`).
    #[serde(default)]
    pub publish_families: Vec<String>,
    /// The trees where a paint family may not be declared as a type.
    ///
    /// Core owns the mechanisms (`Color`, `Pass`, `MaskOp`); the vocabulary owns the families that
    /// compose them, so a `struct Shadow` in core would make the twelfth family a core commit.
    /// Empty turns the rule off.
    #[serde(default)]
    pub paint_family_roots: Vec<String>,
    /// The family names refused as declared type names in those roots.
    #[serde(default)]
    pub paint_families: Vec<String>,
    /// The grammar crates that edit spelling families: one family, one editor.
    #[serde(default)]
    pub spelling_editors: Vec<SpellingEditor>,
    /// Rule ids that also scan test sources.
    ///
    /// Policy and practice rules skip `tests/`, `*_tests.rs` and `#[cfg(test)]`
    /// modules by convention: a fixture legitimately builds the run-time form and
    /// a test may read whatever it likes. A rule about *tests* has to opt in, and
    /// it opts in by rule id rather than by path, so the exemption stays about
    /// the rule instead of about a package. See [`Config::scans_tests`].
    pub scan_tests: Vec<String>,
}

/// A direct dependency that must not appear in a package's normal dependencies.
#[derive(Clone, Debug, Deserialize)]
pub struct ForbiddenManifestDependency {
    /// Workspace-relative Cargo manifest path.
    pub manifest: String,
    /// Dependency key under `[dependencies]`.
    pub dependency: String,
}

/// One rung of the ladder: the directory prefix that belongs to it, and its name.
#[derive(Clone, Debug, Deserialize)]
pub struct LadderRung {
    /// Workspace-relative directory, e.g. `crates/core`.
    pub prefix: String,
    /// What a violation message calls it, e.g. `riode-core`.
    pub name: String,
}

/// A family with its own licence: a path prefix, and the SPDX identifier its crates must state.
#[derive(Clone, Debug, Deserialize)]
pub struct LicenseOverride {
    /// Workspace-relative directory prefix, e.g. `crates/maio`.
    pub prefix: String,
    /// The SPDX identifier, e.g. `Apache-2.0`.
    pub license: String,
}

/// A grammar crate: where its families live, and what a violation message calls it.
#[derive(Clone, Debug, Deserialize)]
pub struct SpellingEditor {
    /// Workspace-relative `src/` directory, e.g. `crates/core/grammar/src`.
    pub path: String,
    /// The crate's name, as the message prints it.
    pub name: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            roots: roots(),
            skip_dirs: skip_dirs(),
            max_code_lines: max_code_lines(),
            header_prefixes: Vec::new(),
            allow_module_doc: allow_module_doc(),
            baseline: baseline(),
            clippy_baseline: clippy_baseline(),
            forbidden_manifest_dependencies: Vec::new(),
            feature_opt_out_roots: Vec::new(),
            panic_allow: Vec::new(),
            panic_skip: Vec::new(),
            practice_deny: Vec::new(),
            neutral_roots: Vec::new(),
            crate_owners: Vec::new(),
            ladder: Vec::new(),
            crate_license: String::new(),
            license_overrides: Vec::new(),
            publish_crates: Vec::new(),
            publish_families: Vec::new(),
            paint_family_roots: Vec::new(),
            paint_families: Vec::new(),
            spelling_editors: Vec::new(),
            scan_tests: Vec::new(),
        }
    }
}

impl Config {
    /// Whether `rule` also scans test sources.
    ///
    /// Matched on the rule id with or without its family prefix, so a policy file
    /// may name either `vacuous-assertion` or `practice:vacuous-assertion`.
    pub fn scans_tests(&self, rule: &str) -> bool {
        let bare = rule.rsplit(':').next().unwrap_or(rule);
        self.scan_tests
            .iter()
            .any(|listed| listed == rule || listed == bare)
    }

    /// Whether `relative` is one of the backend-neutral paths.
    ///
    /// Prefix-matched on path components, like `panic_skip`: `crates/core/riode-core/src/scene`
    /// covers the module and does not cover `crates/core/riode-core/src/scene_tools`.
    pub fn is_neutral(&self, relative: &str) -> bool {
        self.neutral_roots.iter().any(|prefix| {
            let prefix = prefix.trim_end_matches('/');
            relative == prefix
                || relative
                    .strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    }

    /// Whether a best-practice finding in `relative` blocks the gate.
    ///
    /// Prefix-matched on path components, like `panic_skip`: `practice_deny:
    /// ["crates/ui"]` covers the crate and does not cover
    /// `crates/ui-extras`.
    pub fn denies_practice(&self, relative: &str) -> bool {
        self.practice_deny.iter().any(|prefix| {
            let prefix = prefix.trim_end_matches('/');
            relative == prefix
                || relative
                    .strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    }
}

impl Config {
    pub fn baseline_path(&self, root: &Path) -> PathBuf {
        root.join(&self.baseline)
    }

    pub fn clippy_baseline_path(&self, root: &Path) -> PathBuf {
        root.join(&self.clippy_baseline)
    }
}

fn roots() -> Vec<String> {
    vec!["src".into()]
}
fn skip_dirs() -> Vec<String> {
    vec![
        "target".into(),
        ".git".into(),
        "node_modules".into(),
        "vendor".into(),
    ]
}
fn max_code_lines() -> usize {
    250
}
fn allow_module_doc() -> bool {
    true
}
fn baseline() -> String {
    "riode-lint-baseline.txt".into()
}
fn clippy_baseline() -> String {
    "riode-lint-clippy-baseline.json".into()
}
