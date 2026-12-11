// Responsibility: Enforces that a dependency edge never points up the crate ladder.

//! `roadmap/crate.md` orders the crates into rungs, and the order is a claim about the code: an
//! application reads the vocabulary, the vocabulary reads a service toolkit, the toolkit reads the
//! engine, and the engine reads the grammars. What makes the ladder worth writing down is that it
//! also forbids the arrow in the other direction — a `riode-core` that reaches for a toolkit crate
//! is core depending on a consumer of core, and the cycle that follows is discovered by cargo at
//! the worst possible moment.
//!
//! The rule reads *locations*, not names: every path dependency resolves to a directory, the
//! directory resolves to a rung, and an edge to a higher rung is the violation. Registry
//! dependencies are out of scope — there is no location to compare, and a version number is not
//! one.

use std::path::Path;

use crate::baseline::Violations;
use crate::manifest::{self, normalize};
use crate::Config;

pub(crate) fn inspect(root: &Path, config: &Config) -> Violations {
    let mut violations = Violations::new();
    if config.ladder.is_empty() {
        return violations;
    }
    for package in manifest::packages(root).values() {
        let Some(own) = rung(&package.dir, root, config) else {
            continue;
        };
        for (dependency, dir) in package.path_dependencies() {
            let Some(target) = rung(&dir, root, config) else {
                continue;
            };
            if target.index >= own.index {
                continue;
            }
            violations.insert((
                "crate-ladder".into(),
                format!(
                    "{}:{dependency} -> {} (the edge climbs from `{}` to `{}`)",
                    package.manifest_path(root),
                    target.name,
                    own.name,
                    target.name
                ),
            ));
        }
    }
    violations
}

/// A rung: where a directory sits in the order, and the name the message prints.
struct Rung<'a> {
    index: usize,
    name: &'a str,
}

/// The rung a crate directory sits on.
///
/// The *longest* configured prefix wins, so `crates/core/grammar/` can be a rung below
/// `crates/core/` without the outer prefix swallowing it.
fn rung<'a>(dir: &Path, root: &Path, config: &'a Config) -> Option<Rung<'a>> {
    let relative = normalize(dir).strip_prefix(root).ok()?.to_str()?.to_owned();
    config
        .ladder
        .iter()
        .enumerate()
        .filter(|(_, rung)| {
            let prefix = rung.prefix.trim_end_matches('/');
            relative == prefix || relative.starts_with(&format!("{prefix}/"))
        })
        .max_by_key(|(_, rung)| rung.prefix.len())
        .map(|(index, rung)| Rung {
            index,
            name: &rung.name,
        })
}

#[cfg(test)]
#[path = "ladder_tests.rs"]
mod tests;
