// Responsibility: Enforces that every crate is published, states its licence, and marks itself
// internal in its description when nobody is meant to install it.

//! `roadmap/crate.md` opens with the rule the whole ladder hangs on: **two crates are installable**
//! — `riode` and `riode-primitives` — plus the ones a user names beside them, the backend, the
//! toolkit family, and `maio`, which is a product of its own.
//!
//! Every crate in the tree ships, and that is a decision, not an accident of defaults: a published
//! `riode` needs its dependencies published whether or not anyone installs them, so `publish =
//! false` cannot say "internal". Three facts say it instead, and each one is checkable:
//!
//! - **`publish` is stated and it is `true`.** Absent means "true, probably", which is exactly the
//!   ambiguity a manifest should not have, and `false` is a claim this tree does not make.
//! - **The licence is the workspace's** (`OSL-3.0`): inherited with `license.workspace = true`, or
//!   spelled out by a crate that cannot inherit because it is parked outside the workspace.
//! - **The description starts with `Internal — `** for every crate nobody is meant to install, and
//!   then says what enables it. That line is what a developer sees in the manifest and in any
//!   registry listing, and it is the only surface that can carry "reach me through a product".
//!
//! The README is checked too, and for a reason the manifest rule learned the hard way: the licence
//! moved from `OSL-3.0` to `OSL-3.0` in every manifest and twenty-three READMEs went on saying the
//! old one for two commits, because a `license` field is not the only place a crate states its
//! licence. A claim that appears twice can disagree with itself, so both are read.

use std::path::Path;

use crate::baseline::Violations;
use crate::files;
use crate::manifest;
use crate::Config;

/// The prefix an internal crate's description begins with, before what enables it.
pub(crate) const INTERNAL_PREFIX: &str = "Internal — ";

pub(crate) fn inspect(root: &Path, config: &Config) -> Violations {
    let mut violations = Violations::new();
    if config.publish_crates.is_empty()
        && config.publish_families.is_empty()
        && config.crate_license.is_empty()
        && config.license_overrides.is_empty()
    {
        return violations;
    }
    for package in manifest::packages(root).values() {
        let path = package.manifest_path(root);
        match package.publish() {
            None => violations.insert((
                "crate-publish".into(),
                format!("{path}: state `publish` — absent is not a decision"),
            )),
            Some(false) => violations.insert((
                "crate-publish".into(),
                format!(
                    "{path}: every crate here ships — an internal is marked `{INTERNAL_PREFIX}` in \
                     its description, not `publish = false`"
                ),
            )),
            Some(true) => false,
        };
        let relative = files::relative(root, &package.dir);
        if let Some(expected) = license_for(&relative, &config.crate_license, config) {
            if let Err(reason) = package.license(expected, &config.crate_license) {
                violations.insert(("crate-license".into(), format!("{path}: {reason}")));
            }
        }
        if let Some(expected) = license_for(&relative, &config.crate_license, config) {
            if let Err(reason) = readme_license(&package.dir, expected) {
                violations.insert(("readme-license".into(), format!("{path}: {reason}")));
            }
        }
        let product = is_product(&relative, config);
        if !product
            && !package
                .description()
                .is_some_and(|text| text.starts_with(INTERNAL_PREFIX))
        {
            violations.insert((
                "crate-description".into(),
                format!(
                    "{path}: description starts with `{INTERNAL_PREFIX}` and then what enables it"
                ),
            ));
        }
    }
    violations
}

/// Whether the crate's `README.md` agrees with `expected`.
///
/// Only lines that make the claim are read — `Licensed under <id>.` — because a README that says
/// nothing is a missing sentence, not a claim. When it does say something, it has to say the same
/// thing the manifest says: the reader who opens the README is not going to open the manifest to
/// check.
fn readme_license(dir: &Path, expected: &str) -> Result<(), String> {
    let path = dir.join("README.md");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    for line in text.lines() {
        let Some(rest) = line
            .to_ascii_lowercase()
            .strip_prefix("licensed under ")
            .map(str::to_owned)
        else {
            continue;
        };
        let claimed = rest.trim_end_matches('.').trim().to_owned();
        if claimed != expected.to_ascii_lowercase() {
            return Err(format!(
                "README.md says `Licensed under {claimed}`, the manifest says `{expected}`"
            ));
        }
    }
    Ok(())
}

/// The licence a crate must state: its family's, else the workspace's.
///
/// A family that overrides it must spell the licence out — inheriting would give it the workspace's,
/// which is the drift this exists to catch.
pub(crate) fn license_for<'a>(
    relative: &str,
    workspace: &'a str,
    config: &'a Config,
) -> Option<&'a str> {
    if let Some(override_) = config.license_overrides.iter().find(|candidate| {
        let prefix = candidate.prefix.trim_end_matches('/');
        relative == prefix
            || relative
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('/'))
    }) {
        return Some(&override_.license);
    }
    (!workspace.is_empty()).then_some(workspace)
}

/// Whether a crate is one a user may install by name.
fn is_product(relative: &str, config: &Config) -> bool {
    config.publish_crates.iter().any(|path| relative == *path)
        || config.publish_families.iter().any(|family| {
            let family = family.trim_end_matches('/');
            relative
                .strip_prefix(family)
                .is_some_and(|rest| rest.starts_with('/'))
        })
}

#[cfg(test)]
#[path = "publish_tests.rs"]
mod tests;
