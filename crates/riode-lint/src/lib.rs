// Responsibility: Distributable linter engine for Rust coding-practice policy.

#![allow(clippy::redundant_pub_crate)] // modules are intentionally private; items are crate-internal

mod baseline;
mod dependency;
pub mod cli;
mod clippy;
mod config;
mod files;
mod policy;

use std::path::Path;

pub use config::{Config, ForbiddenManifestDependency};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    Check,
    Update,
    Report,
}

/// Runs the configured policy checks and the Clippy warning ratchet.
pub(crate) fn run(root: &Path, config: &Config, action: Action) -> u8 {
    match action {
        Action::Check => policy::check(root, config).max(clippy::check(root, config)),
        Action::Update => policy::update(root, config).max(clippy::update(root, config)),
        Action::Report => policy::report(root, config),
    }
}
