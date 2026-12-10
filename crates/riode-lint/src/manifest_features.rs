// Responsibility: Enforces that a facade's dependency subtree opts out of dependency defaults.

//! An internal edge that leaves `default-features` on hands back the defaults the caller turned
//! off. `cargo build -p <facade> --no-default-features` then builds something that is not minimal,
//! and nothing says so: feature unification is a union, so one forgotten edge anywhere in the
//! subtree re-enables a feature for the whole build.
//!
//! That is an invariant carried by a convention — "every edge must forward the opt-out" — and a
//! convention is exactly what this tool is for. The rule reads the manifests directly rather than
//! asking `cargo tree`, because `cargo tree` answers for one resolution of one configuration, and
//! what is being checked is the manifests an author writes.
//!
//! The scope is the subtree of the configured roots, walked over path dependencies that name a
//! workspace member. A dependency whose own `default` is empty is not a violation: nothing comes
//! back through it, and demanding `default-features = false` there would be noise.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item};

use crate::baseline::Violations;
use crate::files;
use crate::Config;

/// One workspace member: where its manifest is, and what it declares.
struct Member {
    path: PathBuf,
    manifest: DocumentMut,
}

pub(crate) fn inspect(root: &Path, config: &Config) -> Violations {
    let mut violations = Violations::new();
    if config.feature_opt_out_roots.is_empty() {
        return violations;
    }
    let members = workspace_members(root, config);
    for facade in &config.feature_opt_out_roots {
        let Some((name, _)) = members.iter().find(|(_, member)| {
            member.path == root.join(facade)
        }) else {
            violations.insert(("manifest-default-features".into(), format!("{facade}: not a manifest with a [package] name")));
            continue;
        };
        for edge in offending_edges(root, &members, name) {
            violations.insert(("manifest-default-features".into(), edge));
        }
    }
    violations
}

/// The workspace's manifests by package name.
fn workspace_members(root: &Path, config: &Config) -> BTreeMap<String, Member> {
    let mut members = BTreeMap::new();
    for dir in &config.roots {
        walk(&root.join(dir), config, &mut members);
    }
    members
}

fn walk(dir: &Path, config: &Config, members: &mut BTreeMap<String, Member>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name();
            if config.skip_dirs.iter().any(|skip| name == skip.as_str()) {
                continue;
            }
            walk(&path, config, members);
            continue;
        }
        if path.file_name().is_some_and(|name| name == "Cargo.toml") {
            let Ok(source) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(manifest) = source.parse::<DocumentMut>() else {
                continue;
            };
            if let Some(name) = package_name(&manifest) {
                members.insert(name, Member { path, manifest });
            }
        }
    }
}

fn package_name(manifest: &DocumentMut) -> Option<String> {
    manifest
        .get("package")?
        .get("name")?
        .as_str()
        .map(str::to_owned)
}

/// The package a dependency key names, honouring a `package = "…"` rename.
fn dependency_target(key: &str, spec: &Item) -> (String, PathBuf) {
    let table = spec.as_table_like();
    let name = table
        .and_then(|table| table.get("package"))
        .and_then(Item::as_str)
        .unwrap_or(key)
        .to_owned();
    let relative = table
        .and_then(|table| table.get("path"))
        .and_then(Item::as_str)
        .unwrap_or_default()
        .to_owned();
    (name, PathBuf::from(relative))
}

/// Every edge in `subtree` that leaves `default-features` on a dependency with a non-empty default.
fn offending_edges(root: &Path, members: &BTreeMap<String, Member>, root_name: &str) -> Vec<String> {
    let subtree = subtree(members, root_name);
    let mut edges = Vec::new();
    for name in &subtree {
        let Some(member) = members.get(name) else {
            continue;
        };
        let relative = files::relative(root, &member.path);
        let Some(dependencies) = member
            .manifest
            .get("dependencies")
            .and_then(Item::as_table_like)
        else {
            continue;
        };
        for (key, spec) in dependencies.iter() {
            let (target, path) = dependency_target(key, spec);
            if path.as_os_str().is_empty() || !subtree.contains(&target) {
                continue;
            }
            let Some(dependency) = members.get(&target) else {
                continue;
            };
            if declares_default(&dependency.manifest) && leaves_defaults_on(spec) {
                edges.push(format!("{relative}:{key} -> {target}"));
            }
        }
    }
    edges
}

/// The members reachable from `root_name` over path dependencies.
fn subtree(members: &BTreeMap<String, Member>, root_name: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut stack = vec![root_name.to_owned()];
    while let Some(name) = stack.pop() {
        if seen.contains(&name) {
            continue;
        }
        seen.push(name.clone());
        let Some(member) = members.get(&name) else {
            continue;
        };
        let Some(dependencies) = member
            .manifest
            .get("dependencies")
            .and_then(Item::as_table_like)
        else {
            continue;
        };
        for (key, spec) in dependencies.iter() {
            let (target, path) = dependency_target(key, spec);
            if !path.as_os_str().is_empty() {
                stack.push(target);
            }
        }
    }
    seen
}

/// Whether the crate declares a `default` feature that is more than the empty list.
fn declares_default(manifest: &DocumentMut) -> bool {
    manifest
        .get("features")
        .and_then(|features| features.get("default"))
        .and_then(Item::as_array)
        .is_some_and(|array| !array.is_empty())
}

/// Whether the edge inherits defaults: absent means yes, and only a literal `false` says no.
fn leaves_defaults_on(spec: &Item) -> bool {
    spec.as_table_like()
        .and_then(|table| table.get("default-features"))
        .and_then(Item::as_bool)
        != Some(false)
}

#[cfg(test)]
#[path = "manifest_features_tests.rs"]
mod tests;
