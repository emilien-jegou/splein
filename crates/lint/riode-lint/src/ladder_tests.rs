// Responsibility: Verifies the ladder rule: an edge down is accepted, an edge up is reported.

use super::inspect;
use crate::{Config, LadderRung};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn tree(files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "riode-lint-ladder-{}-{}",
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
        ladder: [
            ("crates/riode", "riode"),
            ("crates/primitives", "riode-primitives"),
            ("crates/toolkit", "the toolkit"),
            ("crates/core", "riode-core"),
            ("crates/core/grammar", "riode-grammar"),
        ]
        .into_iter()
        .map(|(prefix, name)| LadderRung {
            prefix: prefix.to_owned(),
            name: name.to_owned(),
        })
        .collect(),
        ..Config::default()
    }
}

#[test]
fn an_edge_down_the_ladder_is_accepted() {
    let root = tree(&[
        (
            "crates/primitives/Cargo.toml",
            "[package]\nname = \"riode-primitives\"\n\n[dependencies]\nriode-toolkit-net = { path = \"../toolkit/riode-toolkit-net\" }\nriode-core = { path = \"../core/riode-core\" }\n",
        ),
        (
            "crates/toolkit/riode-toolkit-net/Cargo.toml",
            "[package]\nname = \"riode-toolkit-net\"\n",
        ),
        (
            "crates/core/riode-core/Cargo.toml",
            "[package]\nname = \"riode-core\"\n",
        ),
    ]);
    assert!(inspect(&root, &config()).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn an_edge_up_the_ladder_is_reported_and_names_both_rungs() {
    let root = tree(&[
        (
            "crates/core/riode-core/Cargo.toml",
            "[package]\nname = \"riode-core\"\n\n[dependencies]\nriode-toolkit-net = { path = \"../../toolkit/riode-toolkit-net\" }\n",
        ),
        (
            "crates/toolkit/riode-toolkit-net/Cargo.toml",
            "[package]\nname = \"riode-toolkit-net\"\n",
        ),
    ]);
    let found: Vec<_> = inspect(&root, &config()).into_iter().collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "crate-ladder");
    assert!(
        found[0].1.contains("climbs from `riode-core` to `the toolkit`"),
        "{}",
        found[0].1
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_longest_prefix_decides_the_rung() {
    // `crates/core/grammar` is below `crates/core`, so an edge from the engine to it points down.
    let root = tree(&[
        (
            "crates/core/grammar/Cargo.toml",
            "[package]\nname = \"riode-grammar\"\n",
        ),
        (
            "crates/core/riode-core/Cargo.toml",
            "[package]\nname = \"riode-core\"\n\n[dependencies]\nriode-grammar = { path = \"../grammar\" }\n",
        ),
    ]);
    assert!(inspect(&root, &config()).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_registry_dependency_is_not_a_rung_to_compare() {
    let root = tree(&[(
        "crates/core/riode-core/Cargo.toml",
        "[package]\nname = \"riode-core\"\n\n[dependencies]\nserde = \"1\"\n",
    )]);
    assert!(inspect(&root, &config()).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}
