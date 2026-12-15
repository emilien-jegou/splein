// Responsibility: Distributable linter engine for Rust coding-practice policy.

#![allow(clippy::redundant_pub_crate)] // modules are intentionally private; items are crate-internal

mod allow;
mod baseline;
mod bodies;
mod calls;
pub mod cli;
mod clippy;
mod complexity;
mod config;
mod config_file;
mod dependency;
mod elements;
mod files;
mod guards;
mod ladder;
mod layout;
mod manifest;
mod manifest_features;
mod neutrals;
mod panics;
mod policy;
mod practices;
mod practices_matchers;
mod practices_table;
mod publish;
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
        Action::Check => policy::check(root, config)
            .max(clippy::check(root, config))
            .max(complexity::report(root, config)),
        Action::Update => policy::update(root, config).max(clippy::update(root, config)),
        Action::Report => policy::report(root, config),
    }
}
