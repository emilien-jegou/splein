// Responsibility: Enforces that a crate's `publish` flag agrees with the ladder, and that the crates
// nobody installs say so in their description.

//! `roadmap/crate.md` opens with the rule the whole ladder hangs on: **two crates are installable**
//! — `riode` and `riode-primitives` — plus the ones a user names beside them, the backend and the
//! toolkit family. Everything else exists because cargo requires it: a proc-macro crate cannot be a
//! module, `wgpu` has to leave the graph with nothing behind it, the inspector is a `cdylib` away
//! from being the app.
//!
//! `publish = false` cannot express that, and the reason is worth stating where the rule is: a
//! published crate needs its dependencies published, so an installable `riode` makes `riode-core`
//! publishable whether or not anyone installs it. "Internal" is therefore a claim about *the
//! description*, not about the flag — and the flag follows the dependency graph, which this rule
//! computes rather than restates: a crate in a product's path-dependency closure must be
//! publishable, and a crate outside it must not be.
//!
//! So two facts become visible to a reader who never opens this file: the `publish` flag is stated
//! (absent means "true, probably", which is exactly the ambiguity a manifest should not have), and
//! an internal crate's description starts with `Internal — ` and then what enables it, which is the
//! line a developer sees in the manifest and in any registry listing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::baseline::Violations;
use crate::files;
use crate::manifest::{self, Package};
use crate::Config;

/// The prefix an internal crate's description begins with, before what enables it.
pub(crate) const INTERNAL_PREFIX: &str = "Internal — ";

pub(crate) fn inspect(root: &Path, config: &Config) -> Violations {
    let mut violations = Violations::new();
    if config.publish_crates.is_empty() && config.publish_families.is_empty() {
        return violations;
    }
    let packages = manifest::packages(root);
    let products = installable(root, &packages, config);
    let chain = closure(&packages, &products);
    for package in packages.values() {
        let path = package.manifest_path(root);
        let installable = chain.contains(&package.name);
        match package.publish() {
            None => violations.insert((
                "crate-publish".into(),
                format!("{path}: state `publish` — absent is not a decision"),
            )),
            Some(true) if !installable => violations.insert((
                "crate-publish".into(),
                format!("{path}: nothing installable depends on it, so `publish = false`"),
            )),
            Some(false) if installable => violations.insert((
                "crate-publish".into(),
                format!(
                    "{path}: a published product depends on it, so it is publishable — the \
                     `{INTERNAL_PREFIX}` description is what keeps it out of sight"
                ),
            )),
            Some(_) => false,
        };
        if !products.contains(&package.name) && !is_internal(package) {
            violations.insert((
                "crate-description".into(),
                format!("{path}: description starts with `{INTERNAL_PREFIX}` and then what enables it"),
            ));
        }
    }
    violations
}

/// Whether the description carries the internal prefix.
fn is_internal(package: &Package) -> bool {
    package
        .description()
        .is_some_and(|text| text.starts_with(INTERNAL_PREFIX))
}

/// The packages a user installs by name.
fn installable(root: &Path, packages: &BTreeMap<String, Package>, config: &Config) -> BTreeSet<String> {
    packages
        .values()
        .filter(|package| {
            let relative = files::relative(root, &package.dir);
            config.publish_crates.contains(&relative)
                || config.publish_families.iter().any(|family| {
                    let family = family.trim_end_matches('/');
                    relative
                        .strip_prefix(family)
                        .is_some_and(|rest| rest.starts_with('/'))
                })
        })
        .map(|package| package.name.clone())
        .collect()
}

/// The products, and everything they reach over path dependencies.
///
/// This is what `cargo publish` walks: a package cannot be published unless every dependency it
/// names by version can be too, so the set of crates that *have* to be publishable is not a policy
/// choice — it is this walk.
fn closure(packages: &BTreeMap<String, Package>, products: &BTreeSet<String>) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut stack: Vec<String> = products.iter().cloned().collect();
    while let Some(name) = stack.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        let Some(package) = packages.get(&name) else {
            continue;
        };
        for (target, _) in package.path_dependencies() {
            stack.push(target);
        }
    }
    seen
}

#[cfg(test)]
#[path = "publish_tests.rs"]
mod tests;
