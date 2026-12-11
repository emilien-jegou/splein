// Responsibility: Verifies that layout, ladder and publish reads of a manifest agree with the file.

use super::{packages, Package};
use std::path::PathBuf;

/// A throwaway tree holding `(relative path, contents)` files.
fn tree(files: &[(&str, &str)]) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "riode-lint-manifest-{}-{}",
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

#[test]
fn a_package_is_keyed_by_its_name_and_holds_its_directory() {
    let root = tree(&[(
        "crates/primitives/Cargo.toml",
        "[package]\nname = \"riode-primitives\"\n",
    )]);
    let found = packages(&root);
    let package: &Package = found.get("riode-primitives").unwrap();
    assert_eq!(package.dir, root.join("crates/primitives"));
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn publish_and_description_are_read_from_the_package_table() {
    let root = tree(&[
        (
            "crates/core/riode-core/Cargo.toml",
            "[package]\nname = \"riode-core\"\npublish = false\ndescription = \"Internal — the engine\"\n",
        ),
        (
            "crates/primitives/Cargo.toml",
            "[package]\nname = \"riode-primitives\"\ndescription = \"the vocabulary\"\n",
        ),
    ]);
    let found = packages(&root);
    let engine = found.get("riode-core").unwrap();
    assert_eq!(engine.publish(), Some(false));
    assert_eq!(engine.description(), Some("Internal — the engine"));
    // Absent is not `true`: the rule that demands an explicit statement needs the difference.
    assert_eq!(found.get("riode-primitives").unwrap().publish(), None);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_renamed_path_dependency_resolves_to_the_package_it_names() {
    let root = tree(&[(
        "crates/riode/Cargo.toml",
        "[package]\nname = \"riode\"\n\n[dependencies]\nalias = { package = \"riode-core\", path = \"../core/riode-core\" }\nregistry = { version = \"1\" }\n",
    )]);
    let found = packages(&root);
    let edges = found.get("riode").unwrap().path_dependencies();
    assert_eq!(
        edges,
        vec![(
            "riode-core".to_owned(),
            root.join("crates/riode/../core/riode-core")
        )]
    );
    std::fs::remove_dir_all(&root).unwrap();
}
