// Responsibility: Enforces configured direct-dependency boundaries in Cargo manifests.

use std::path::Path;

use crate::baseline::Violations;
use crate::files;
use crate::{Config, ForbiddenManifestDependency};

pub(crate) fn inspect(root: &Path, config: &Config) -> Violations {
    config
        .forbidden_manifest_dependencies
        .iter()
        .flat_map(|rule| inspect_one(root, rule))
        .collect()
}

fn inspect_one(root: &Path, rule: &ForbiddenManifestDependency) -> Violations {
    let path = root.join(&rule.manifest);
    let relative = files::relative(root, &path);
    let Ok(source) = std::fs::read_to_string(&path) else {
        return std::iter::once(("dependency-manifest".into(), relative)).collect();
    };
    let Ok(manifest) = source.parse::<toml_edit::DocumentMut>() else {
        return std::iter::once(("dependency-manifest".into(), relative)).collect();
    };
    let forbidden = manifest
        .get("dependencies")
        .and_then(toml_edit::Item::as_table)
        .is_some_and(|dependencies| dependencies.contains_key(&rule.dependency));
    if forbidden {
        std::iter::once((
            "dependency-boundary".into(),
            format!("{relative}:{}", rule.dependency),
        ))
        .collect()
    } else {
        Violations::new()
    }
}

#[cfg(test)]
#[path = "dependency_tests.rs"]
mod tests;
