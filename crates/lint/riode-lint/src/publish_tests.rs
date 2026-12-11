// Responsibility: Verifies the publish flag against the dependency chain, and the `Internal — `
// description rule.

use super::inspect;
use crate::Config;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn tree(files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "riode-lint-publish-{}-{}",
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
        publish_crates: vec!["crates/riode".to_owned(), "crates/primitives".to_owned()],
        publish_families: vec!["crates/toolkit".to_owned()],
        ..Config::default()
    }
}

#[test]
fn a_product_and_the_chain_below_it_are_publishable() {
    let root = tree(&[
        (
            "crates/primitives/Cargo.toml",
            "[package]\nname = \"riode-primitives\"\npublish = true\ndescription = \"the vocabulary\"\n\n[dependencies]\nriode-core = { path = \"../core/riode-core\" }\n",
        ),
        (
            "crates/core/riode-core/Cargo.toml",
            "[package]\nname = \"riode-core\"\npublish = true\ndescription = \"Internal — the engine\"\n",
        ),
    ]);
    assert!(inspect(&root, &config()).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_chain_outranks_the_flag_a_reviewer_would_write() {
    // Core is not a product, and `publish = false` is what it looks like it should say. It cannot:
    // a published vocabulary depends on it.
    let root = tree(&[
        (
            "crates/primitives/Cargo.toml",
            "[package]\nname = \"riode-primitives\"\npublish = true\ndescription = \"the vocabulary\"\n\n[dependencies]\nriode-core = { path = \"../core/riode-core\" }\n",
        ),
        (
            "crates/core/riode-core/Cargo.toml",
            "[package]\nname = \"riode-core\"\npublish = false\ndescription = \"Internal — the engine\"\n",
        ),
    ]);
    let found: Vec<_> = inspect(&root, &config()).into_iter().collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "crate-publish");
    assert!(found[0].1.contains("publishable"), "{}", found[0].1);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_crate_nothing_installable_reaches_may_not_be_publishable() {
    let root = tree(&[(
        "crates/bench/riode-bench/Cargo.toml",
        "[package]\nname = \"riode-bench\"\npublish = true\ndescription = \"Internal — workloads\"\n",
    )]);
    let found: Vec<_> = inspect(&root, &config()).into_iter().collect();
    assert_eq!(found.len(), 1);
    assert!(found[0].1.contains("nothing installable depends on it"), "{}", found[0].1);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn an_internal_crate_that_is_published_says_so_in_its_description() {
    let root = tree(&[
        (
            "crates/primitives/Cargo.toml",
            "[package]\nname = \"riode-primitives\"\npublish = true\ndescription = \"the vocabulary\"\n\n[dependencies]\nriode-grammar = { path = \"../core/grammar\" }\n",
        ),
        (
            "crates/core/grammar/Cargo.toml",
            "[package]\nname = \"riode-grammar\"\npublish = true\ndescription = \"the kit\"\n",
        ),
    ]);
    let found: Vec<_> = inspect(&root, &config()).into_iter().collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "crate-description");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_missing_publish_flag_is_reported_even_for_a_product() {
    let root = tree(&[(
        "crates/riode/Cargo.toml",
        "[package]\nname = \"riode\"\ndescription = \"the app\"\n",
    )]);
    let found: Vec<_> = inspect(&root, &config()).into_iter().collect();
    assert_eq!(found.len(), 1);
    assert!(found[0].1.contains("absent is not a decision"), "{}", found[0].1);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn no_configured_products_means_the_rule_is_off() {
    let root = tree(&[(
        "crates/core/riode-core/Cargo.toml",
        "[package]\nname = \"riode-core\"\n",
    )]);
    assert!(inspect(&root, &Config::default()).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}
