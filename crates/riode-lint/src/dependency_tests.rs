// Responsibility: Verifies configured Cargo dependency-boundary checks.

use super::inspect;
use crate::{Config, ForbiddenManifestDependency};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn temp_root() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "riode-lint-dependency-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

#[test]
fn dev_dependency_does_not_violate_normal_dependency_boundary() {
    let root = temp_root();
    std::fs::create_dir_all(root.join("crates/primitives")).unwrap();
    std::fs::write(
        root.join("crates/primitives/Cargo.toml"),
        "[dependencies]\nriode-core = \"0.2\"\n[dev-dependencies]\nriode-elements = \"0.2\"\n",
    )
    .unwrap();
    let config = Config {
        forbidden_manifest_dependencies: vec![ForbiddenManifestDependency {
            manifest: "crates/primitives/Cargo.toml".into(),
            dependency: "riode-elements".into(),
        }],
        ..Config::default()
    };

    assert!(inspect(&root, &config).is_empty());

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn normal_dependency_violation_is_reported() {
    let root = temp_root();
    std::fs::create_dir_all(root.join("crates/primitives")).unwrap();
    std::fs::write(
        root.join("crates/primitives/Cargo.toml"),
        "[dependencies]\nriode-elements = \"0.2\"\n",
    )
    .unwrap();
    let config = Config {
        forbidden_manifest_dependencies: vec![ForbiddenManifestDependency {
            manifest: "crates/primitives/Cargo.toml".into(),
            dependency: "riode-elements".into(),
        }],
        ..Config::default()
    };

    assert!(inspect(&root, &config).contains(&(
        "dependency-boundary".into(),
        "crates/primitives/Cargo.toml:riode-elements".into()
    )));

    std::fs::remove_dir_all(root).unwrap();
}
