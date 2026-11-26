// Responsibility: Loads and defaults riode-lint policy configuration.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Policy knobs a consuming project supplies in `riode-lint.toml`.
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
        }
    }
}

impl Config {
    /// Loads `path` relative to `root` (or absolute), falling back to defaults
    /// only when the caller asks for the default file and it is absent.
    pub fn load(root: &Path, path: &Path) -> Result<Self, String> {
        let full = if path.is_absolute() {
            path.to_path_buf()
        } else {
            root.join(path)
        };
        let text = fs::read_to_string(&full)
            .map_err(|error| format!("cannot read {}: {error}", full.display()))?;
        toml::from_str(&text).map_err(|error| format!("invalid {}: {error}", full.display()))
    }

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
    vec!["target".into(), ".git".into(), "node_modules".into(), "vendor".into()]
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
