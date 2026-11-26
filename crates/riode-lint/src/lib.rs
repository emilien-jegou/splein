// Responsibility: Distributable linter engine for Rust coding-practice policy.

#![allow(clippy::redundant_pub_crate)] // modules are intentionally private; items are crate-internal

mod baseline;
mod clippy;
mod config;
mod files;
pub mod cli;
mod policy;

use std::path::Path;

pub use config::Config;

/// What the caller wants riode-lint to do.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Check,
    Update,
    Report,
}

/// Runs the configured policy checks and the Clippy warning ratchet.
pub fn run(root: &Path, config: &Config, action: Action) -> u8 {
    match action {
        Action::Check => policy::check(root, config).max(clippy::check(root, config)),
        Action::Update => policy::update(root, config).max(clippy::update(root, config)),
        Action::Report => policy::report(root, config),
    }
}

/// Runs only the structural policy checks.
pub fn policy(root: &Path, config: &Config, action: Action) -> u8 {
    match action {
        Action::Check => policy::check(root, config),
        Action::Update => policy::update(root, config),
        Action::Report => policy::report(root, config),
    }
}

/// Runs only the Clippy warning ratchet.
pub fn clippy(root: &Path, config: &Config, action: Action) -> u8 {
    match action {
        Action::Check => clippy::check(root, config),
        Action::Update => clippy::update(root, config),
        Action::Report => 0,
    }
}
