// Responsibility: Reads every crate manifest under `crates/` into the packages the layout, ladder and
// publish rules share.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use toml_edit::{DocumentMut, Item};

/// One `[package]` in the tree: its name, the manifest, and the directory it lives in.
pub(crate) struct Package {
    pub name: String,
    pub dir: PathBuf,
    pub manifest: DocumentMut,
}

impl Package {
    /// The workspace-relative manifest path, as a violation message prints it.
    pub(crate) fn manifest_path(&self, root: &Path) -> String {
        crate::files::relative(root, &self.dir.join("Cargo.toml"))
    }

    /// Whether the package states `publish = false`; `None` when it states nothing.
    pub(crate) fn publish(&self) -> Option<bool> {
        self.manifest
            .get("package")
            .and_then(|package| package.get("publish"))
            .and_then(Item::as_bool)
    }

    /// The package's `description`, if it has one.
    pub(crate) fn description(&self) -> Option<&str> {
        self.manifest
            .get("package")
            .and_then(|package| package.get("description"))
            .and_then(Item::as_str)
    }

    /// Every normal dependency that names a path, as `(package it resolves to, directory)`.
    ///
    /// A registry dependency has no directory, so it is not here: the rules that read this compare
    /// *locations*, and a version number is not one. `package = "…"` renames are honoured, because
    /// the roadmap's own aliases were the first thing a key-based rule got wrong.
    pub(crate) fn path_dependencies(&self) -> Vec<(String, PathBuf)> {
        let Some(dependencies) = self
            .manifest
            .get("dependencies")
            .and_then(Item::as_table_like)
        else {
            return Vec::new();
        };
        dependencies
            .iter()
            .filter_map(|(key, spec)| {
                let table = spec.as_table_like()?;
                let path = table.get("path")?.as_str()?;
                let name = table
                    .get("package")
                    .and_then(Item::as_str)
                    .unwrap_or(key)
                    .to_owned();
                Some((name, self.dir.join(path)))
            })
            .collect()
    }
}

/// Every package under `crates/`, by name.
///
/// Only `crates/`: the rules that read this are about the crate ladder, and `examples/`, `bench/`
/// workloads and the plugin deliverables are consumers of it rather than rungs in it.
pub(crate) fn packages(root: &Path) -> BTreeMap<String, Package> {
    let mut out = BTreeMap::new();
    collect(&root.join("crates"), &mut out);
    out
}

fn collect(dir: &Path, out: &mut BTreeMap<String, Package>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() == "target" {
                continue;
            }
            collect(&path, out);
            continue;
        }
        if path.file_name().is_some_and(|name| name == "Cargo.toml") {
            if let Some(package) = read(&path) {
                out.insert(package.name.clone(), package);
            }
        }
    }
}

fn read(path: &Path) -> Option<Package> {
    let source = std::fs::read_to_string(path).ok()?;
    let manifest = source.parse::<DocumentMut>().ok()?;
    let name = manifest
        .get("package")?
        .get("name")?
        .as_str()?
        .to_owned();
    Some(Package {
        name,
        dir: normalize(path.parent()?),
        manifest,
    })
}

/// Collapses `.` and `..` without touching the filesystem.
///
/// A manifest's `path = "../core/riode-core"` is a perfectly good spelling and a terrible key:
/// comparing the literal strings would find nothing, and a rule that silently matches nothing is
/// worse than no rule.
pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
#[path = "manifest_tests.rs"]
mod tests;
