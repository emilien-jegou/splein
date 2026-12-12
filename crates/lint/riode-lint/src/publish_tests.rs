// Responsibility: Verifies the publish flag, the licence rule and the `Internal — ` description.

use super::inspect;
use crate::{Config, LicenseOverride};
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
        crate_license: "OSL-3.0".to_owned(),
        license_overrides: vec![LicenseOverride {
            prefix: "crates/maio".to_owned(),
            license: "Apache-2.0".to_owned(),
        }],
        publish_crates: vec!["crates/riode".to_owned(), "crates/primitives".to_owned()],
        publish_families: vec!["crates/toolkit".to_owned(), "crates/maio".to_owned()],
        ..Config::default()
    }
}

#[test]
fn a_product_states_publish_and_inherits_the_workspace_licence() {
    let root = tree(&[(
        "crates/riode/Cargo.toml",
        "[package]\nname = \"riode\"\npublish = true\nlicense.workspace = true\ndescription = \"the app\"\n",
    )]);
    assert!(inspect(&root, &config()).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn every_crate_ships_so_publish_false_is_refused_and_names_the_alternative() {
    // `publish = false` cannot say "internal": a published `riode` needs its dependencies published.
    let root = tree(&[(
        "crates/core/riode-core/Cargo.toml",
        "[package]\nname = \"riode-core\"\npublish = false\nlicense.workspace = true\ndescription = \"Internal — the engine\"\n",
    )]);
    let found: Vec<_> = inspect(&root, &config()).into_iter().collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "crate-publish");
    assert!(found[0].1.contains("Internal — "), "{}", found[0].1);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_missing_publish_flag_is_reported_even_for_a_product() {
    let root = tree(&[(
        "crates/riode/Cargo.toml",
        "[package]\nname = \"riode\"\nlicense.workspace = true\ndescription = \"the app\"\n",
    )]);
    let found: Vec<_> = inspect(&root, &config()).into_iter().collect();
    assert_eq!(found.len(), 1);
    assert!(found[0].1.contains("absent is not a decision"), "{}", found[0].1);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn an_internal_crate_says_so_in_its_description() {
    let root = tree(&[(
        "crates/core/grammar/Cargo.toml",
        "[package]\nname = \"riode-grammar\"\npublish = true\nlicense.workspace = true\ndescription = \"the kit\"\n",
    )]);
    let found: Vec<_> = inspect(&root, &config()).into_iter().collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "crate-description");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_third_licence_is_refused_and_the_expected_one_is_named() {
    let root = tree(&[(
        "crates/core/grammar/Cargo.toml",
        "[package]\nname = \"riode-grammar\"\npublish = true\nlicense = \"MIT\"\ndescription = \"Internal — the kit\"\n",
    )]);
    let found: Vec<_> = inspect(&root, &config()).into_iter().collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "crate-license");
    assert!(found[0].1.contains("`MIT` is not `OSL-3.0`"), "{}", found[0].1);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_family_with_its_own_licence_may_not_inherit_the_workspace_one() {
    // Inheriting is how a crate silently gets the wrong licence: `maio` is Apache-2.0 and the
    // workspace is OSL-3.0, so the literal is the only correct spelling for it.
    let root = tree(&[(
        "crates/maio/maio/Cargo.toml",
        "[package]\nname = \"maio\"\npublish = true\nlicense.workspace = true\ndescription = \"the asset engine\"\n",
    )]);
    let found: Vec<_> = inspect(&root, &config()).into_iter().collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "crate-license");
    assert!(found[0].1.contains("spell it out"), "{}", found[0].1);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_family_spells_its_own_licence_out() {
    let root = tree(&[(
        "crates/maio/maio/Cargo.toml",
        "[package]\nname = \"maio\"\npublish = true\nlicense = \"Apache-2.0\"\ndescription = \"the asset engine\"\n",
    )]);
    assert!(inspect(&root, &config()).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn no_configured_products_means_the_description_rule_is_off() {
    let root = tree(&[(
        "crates/core/riode-core/Cargo.toml",
        "[package]\nname = \"riode-core\"\npublish = true\nlicense.workspace = true\n",
    )]);
    assert!(inspect(&root, &Config::default()).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_readme_that_claims_a_different_licence_is_refused() {
    let root = tree(&[
        (
            "crates/riode/Cargo.toml",
            "[package]\nname = \"riode\"\npublish = true\nlicense.workspace = true\ndescription = \"the app\"\n",
        ),
        (
            "crates/riode/README.md",
            "# riode\n\nLicensed under MIT.\n",
        ),
    ]);
    let found: Vec<_> = inspect(&root, &config()).into_iter().collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "readme-license");
    assert!(
        found[0].1.contains("README.md says `Licensed under mit`"),
        "the message quotes both claims: {}",
        found[0].1
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_readme_that_agrees_or_says_nothing_passes() {
    let root = tree(&[
        (
            "crates/riode/Cargo.toml",
            "[package]\nname = \"riode\"\npublish = true\nlicense.workspace = true\ndescription = \"the app\"\n",
        ),
        ("crates/riode/README.md", "# riode\n\nLicensed under OSL-3.0.\n"),
    ]);
    assert!(inspect(&root, &config()).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}
