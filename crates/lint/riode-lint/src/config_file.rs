// Responsibility: Reads the RON policy file that overrides a base configuration.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Deserializer};

use crate::{Config, ForbiddenManifestDependency, LadderRung, LicenseOverride, SpellingEditor};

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
    crate_owners: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some")]
    ladder: Option<Vec<LadderRung>>,
    #[serde(default, deserialize_with = "some")]
    crate_license: Option<String>,
    #[serde(default, deserialize_with = "some")]
    license_overrides: Option<Vec<LicenseOverride>>,
    #[serde(default, deserialize_with = "some")]
    publish_crates: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some")]
    publish_families: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some")]
    paint_family_roots: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some")]
    paint_families: Option<Vec<String>>,
    #[serde(default, deserialize_with = "some")]
    spelling_editors: Option<Vec<SpellingEditor>>,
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
        if let Some(owners) = patch.crate_owners {
            base.crate_owners = owners;
        }
        if let Some(ladder) = patch.ladder {
            base.ladder = ladder;
        }
        if let Some(license) = patch.crate_license {
            base.crate_license = license;
        }
        if let Some(overrides) = patch.license_overrides {
            base.license_overrides = overrides;
        }
        if let Some(crates) = patch.publish_crates {
            base.publish_crates = crates;
        }
        if let Some(families) = patch.publish_families {
            base.publish_families = families;
        }
        if let Some(roots) = patch.paint_family_roots {
            base.paint_family_roots = roots;
        }
        if let Some(families) = patch.paint_families {
            base.paint_families = families;
        }
        if let Some(editors) = patch.spelling_editors {
            base.spelling_editors = editors;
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
}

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
