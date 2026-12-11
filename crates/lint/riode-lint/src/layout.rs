// Responsibility: Enforces that every crate lives in an owner folder under `crates/`.

//! The crate ladder is a set of rungs, and a rung is a folder: `crates/core/`, `crates/primitives/`,
//! `crates/toolkit/`, and so on (`roadmap/crate.md`). The folder is what a reader uses to answer
//! "who owns this?" before opening a manifest, so a crate parked at `crates/whatever-foo/` is not a
//! naming quibble — it is a crate with no owner, and the twelfth one is how a tree becomes a list
//! of unrelated directories.
//!
//! The two products are the exception the ladder itself defines: `riode` and `riode-primitives`
//! *own* their folder, so `crates/riode/Cargo.toml` is both the owner and the crate. Everything
//! else sits below an owner.

use std::path::Path;

use crate::baseline::Violations;
use crate::files;
use crate::manifest;
use crate::Config;

pub(crate) fn inspect(root: &Path, config: &Config) -> Violations {
    let mut violations = Violations::new();
    if config.crate_owners.is_empty() {
        return violations;
    }
    for package in manifest::packages(root).values() {
        let relative = files::relative(root, &package.dir);
        if owner(&relative, config).is_some() {
            continue;
        }
        violations.insert((
            "crate-layout".into(),
            format!(
                "{}: no owner folder — move it under one of crates/{{{}}}",
                package.manifest_path(root),
                config.crate_owners.join(", ")
            ),
        ));
    }
    violations
}

/// The owner a crate directory belongs to, or `None` when it is not under one.
fn owner<'a>(dir: &str, config: &'a Config) -> Option<&'a str> {
    let rest = dir.strip_prefix("crates/")?;
    let first = rest.split('/').next()?;
    config
        .crate_owners
        .iter()
        .map(String::as_str)
        .find(|owner| *owner == first)
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
