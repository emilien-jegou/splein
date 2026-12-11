// Responsibility: Verifies the owner-folder rule against synthetic crates trees.

use super::inspect;
use crate::Config;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn tree(files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "riode-lint-layout-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    for (relative, contents) in files {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    root
}

fn config() -> Config {
    Config {
        crate_owners: ["riode", "primitives", "core", "toolkit"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        ..Config::default()
    }
}

#[test]
fn a_crate_below_an_owner_folder_is_accepted() {
    let root = tree(&[
        (
            "crates/core/riode-core/Cargo.toml",
            "[package]\nname = \"riode-core\"\n",
        ),
        // A product owns its folder: the owner segment *is* the crate.
        ("crates/riode/Cargo.toml", "[package]\nname = \"riode\"\n"),
        // And a part of a product is one level further down.
        (
            "crates/riode/inspector/Cargo.toml",
            "[package]\nname = \"riode-inspector\"\n",
        ),
    ]);
    assert!(inspect(&root, &config()).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_crate_with_no_owner_folder_is_reported_with_the_owner_list() {
    let root = tree(&[(
        "crates/whatever-foo/Cargo.toml",
        "[package]\nname = \"riode-whatever\"\n",
    )]);
    let found: Vec<_> = inspect(&root, &config()).into_iter().collect();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "crate-layout");
    assert!(
        found[0].1.contains("crates/{riode, primitives, core, toolkit}"),
        "the message names the owners a fix may choose from: {}",
        found[0].1
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn no_configured_owners_means_the_rule_is_off() {
    let root = tree(&[(
        "crates/whatever-foo/Cargo.toml",
        "[package]\nname = \"riode-whatever\"\n",
    )]);
    let config = Config {
        crate_owners: Vec::new(),
        ..Config::default()
    };
    assert!(inspect(&root, &config).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}
