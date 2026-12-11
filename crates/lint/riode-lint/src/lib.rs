// Responsibility: Distributable linter engine for Rust coding-practice policy.

#![allow(clippy::redundant_pub_crate)] // modules are intentionally private; items are crate-internal

mod allow;
mod baseline;
mod bodies;
mod calls;
mod dependency;
mod ladder;
mod layout;
mod manifest;
mod manifest_features;
mod elements;
pub mod cli;
mod clippy;
mod config;
mod config_file;
mod files;
mod guards;
mod neutrals;
mod panics;
mod policy;
mod practices;
mod publish;
mod practices_table;
mod vocabulary;

use std::path::Path;

pub use config::{
    Config, ForbiddenManifestDependency, LadderRung, LicenseOverride, SpellingEditor,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    Check,
    Update,
    Report,
}

/// Runs the configured policy checks and the Clippy warning ratchet.
///
/// Refuses to run against a layout that has no roots: a gate that scans nothing
/// and exits 0 is worse than no gate, because CI stays green.
pub(crate) fn run(root: &Path, config: &Config, action: Action) -> u8 {
    if let Err(message) = files::validate_roots(root, config) {
        eprintln!("riode-lint: {message}");
        eprintln!(
            "riode-lint: linting {}; check `roots` in the policy file",
            root.display()
        );
        return 2;
    }
    match action {
        Action::Check => policy::check(root, config).max(clippy::check(root, config)),
        Action::Update => policy::update(root, config).max(clippy::update(root, config)),
        Action::Report => policy::report(root, config),
    }
}
