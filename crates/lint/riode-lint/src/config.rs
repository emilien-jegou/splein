// Responsibility: Loads and defaults riode-lint policy configuration.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer};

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

/// Optional overrides on top of a base policy. Every key is optional so a
/// project file can stay tiny.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Patch {
    #[serde(default, deserialize_with = "some")]
    roots: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some")]
    skip_dirs: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some")]
    max_code_lines: Option<usize>,
    #[serde(default, deserialize_with = "some")]
    header_prefixes: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some")]
    allow_module_doc: Option<bool>,
    #[serde(default, deserialize_with = "some")]
    baseline: Option<String>,
    #[serde(default, deserialize_with = "some")]
    clippy_baseline: Option<String>,
    #[serde(default, deserialize_with = "some")]
    forbidden_manifest_dependencies: Option<Vec<ForbiddenManifestDependency>>,
    #[serde(default, deserialize_with = "some")]
    panic_allow: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some")]
    panic_skip: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some")]
    practice_deny: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some")]
    neutral_roots: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some")]
    scan_tests: Option<Vec<String>>,
}

/// Accept a plain RON value for an optional field (`max_code_lines: 300`),
/// while an omitted field stays `None`.
fn some<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

impl Config {
    /// Loads `path` relative to `root` (or absolute) on top of `base`.
    pub fn load_onto(root: &Path, path: &Path, mut base: Config) -> Result<Self, String> {
        let full = if path.is_absolute() {
            path.to_path_buf()
        } else {
            root.join(path)
        };
        let text = fs::read_to_string(&full)
            .map_err(|error| format!("cannot read {}: {error}", full.display()))?;
        if !has_content(&text) {
            return Ok(base);
        }
        let patch: Patch =
            ron::from_str(&text).map_err(|error| format!("invalid {}: {error}", full.display()))?;
        if let Some(roots) = patch.roots {
            base.roots = roots;
        }
        if let Some(skip_dirs) = patch.skip_dirs {
            base.skip_dirs = skip_dirs;
        }
        if let Some(max_code_lines) = patch.max_code_lines {
            base.max_code_lines = max_code_lines;
        }
        if let Some(header_prefixes) = patch.header_prefixes {
            base.header_prefixes = header_prefixes;
        }
        if let Some(allow_module_doc) = patch.allow_module_doc {
            base.allow_module_doc = allow_module_doc;
        }
        if let Some(baseline) = patch.baseline {
            base.baseline = baseline;
        }
        if let Some(clippy_baseline) = patch.clippy_baseline {
            base.clippy_baseline = clippy_baseline;
        }
        if let Some(rules) = patch.forbidden_manifest_dependencies {
            base.forbidden_manifest_dependencies = rules;
        }
        if let Some(allow) = patch.panic_allow {
            base.panic_allow = allow;
        }
        if let Some(skip) = patch.panic_skip {
            base.panic_skip = skip;
        }
        if let Some(neutral) = patch.neutral_roots {
            base.neutral_roots = neutral;
        }
        if let Some(deny) = patch.practice_deny {
            base.practice_deny = deny;
        }
        if let Some(rules) = patch.scan_tests {
            base.scan_tests = rules;
        }
        Ok(base)
    }

    /// Loads `path` on top of the generic defaults.
    pub fn load(root: &Path, path: &Path) -> Result<Self, String> {
        Self::load_onto(root, path, Config::default())
    }

    pub fn baseline_path(&self, root: &Path) -> PathBuf {
        root.join(&self.baseline)
    }

    pub fn clippy_baseline_path(&self, root: &Path) -> PathBuf {
        root.join(&self.clippy_baseline)
    }
}

/// True when the file has a value after RON line/block comments are removed.
fn has_content(text: &str) -> bool {
    let mut in_block = false;
    for line in text.lines() {
        let mut rest = line.trim();
        loop {
            if in_block {
                match rest.find("*/") {
                    Some(end) => {
                        rest = rest[end + 2..].trim();
                        in_block = false;
                    }
                    None => break,
                }
            } else if let Some(start) = rest.find("/*") {
                rest = &rest[start..];
                in_block = true;
            } else {
                break;
            }
        }
        if !rest.is_empty() && !rest.starts_with("//") {
            return true;
        }
    }
    false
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
