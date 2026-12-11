// Responsibility: Pins the manifest rule that refuses an internal edge which re-enables defaults.

use std::collections::BTreeMap;
use std::path::Path;

use toml_edit::DocumentMut;

use super::*;

/// A scratch tree: `manifests` is written as `<dir>/Cargo.toml` under each name.
fn tree(name: &str, manifests: &[(&str, &str)]) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("riode-lint-features-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    for (relative, source) in manifests {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, source).expect("write");
    }
    root
}

fn config(facade: &str) -> Config {
    Config {
        roots: vec!["crates".into()],
        feature_opt_out_roots: vec![facade.into()],
        ..Config::default()
    }
}

const FACADE: &str = "\
[package]
name = \"facade\"
[dependencies]
inner = { path = \"../inner\", default-features = false }
";

const INNER_OPTS_OUT: &str = "\
[package]
name = \"inner\"
[features]
default = [\"shaping\"]
shaping = []
[dependencies]
core = { path = \"../core\", default-features = false }
";

const CORE: &str = "\
[package]
name = \"core\"
[features]
default = [\"desktop\"]
desktop = []
";

fn violations_of(name: &str, manifests: &[(&str, &str)]) -> Vec<String> {
    let root = tree(name, manifests);
    let found = inspect(&root, &config("crates/facade/Cargo.toml"));
    let mut ids: Vec<String> = found
        .iter()
        .map(|(id, path)| format!("{id} {path}"))
        .collect();
    ids.sort();
    let _ = std::fs::remove_dir_all(root);
    ids
}

#[test]
fn an_edge_that_forwards_the_opt_out_is_clean() {
    let found = violations_of(
        "clean",
        &[
            ("crates/facade/Cargo.toml", FACADE),
            ("crates/inner/Cargo.toml", INNER_OPTS_OUT),
            ("crates/core/Cargo.toml", CORE),
        ],
    );
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn an_edge_that_leaves_defaults_on_is_refused() {
    // `inner` takes `core` with defaults: what the caller turned off comes back through two crates.
    let inner = INNER_OPTS_OUT.replace(", default-features = false", "");
    let found = violations_of(
        "leaves-on",
        &[
            ("crates/facade/Cargo.toml", FACADE),
            ("crates/inner/Cargo.toml", &inner),
            ("crates/core/Cargo.toml", CORE),
        ],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("manifest-default-features"), "{found:?}");
    assert!(found[0].contains("core"), "{found:?}");
}

#[test]
fn the_facades_own_edge_counts_too() {
    let facade = FACADE.replace(", default-features = false", "");
    let found = violations_of(
        "facade-edge",
        &[
            ("crates/facade/Cargo.toml", &facade),
            ("crates/inner/Cargo.toml", INNER_OPTS_OUT),
            ("crates/core/Cargo.toml", CORE),
        ],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("inner"), "{found:?}");
}

#[test]
fn a_dependency_with_no_default_is_not_an_offence() {
    // `plain` has no `[features] default`, so inheriting its defaults brings nothing back and
    // demanding the opt-out would be noise on every leaf crate in the tree.
    let plain = "[package]\nname = \"plain\"\n";
    let facade = "\
[package]
name = \"facade\"
[dependencies]
plain = { path = \"../plain\" }
";
    let found = violations_of(
        "empty-default",
        &[
            ("crates/facade/Cargo.toml", facade),
            ("crates/plain/Cargo.toml", plain),
        ],
    );
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn a_dev_dependency_is_not_the_build() {
    // A dev-dependency is not in the caller's build at all, so it cannot re-enable anything there.
    let facade = "\
[package]
name = \"facade\"
[dev-dependencies]
inner = { path = \"../inner\" }
";
    let found = violations_of(
        "dev-dep",
        &[
            ("crates/facade/Cargo.toml", facade),
            ("crates/inner/Cargo.toml", INNER_OPTS_OUT),
            ("crates/core/Cargo.toml", CORE),
        ],
    );
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn a_renamed_dependency_is_followed_by_its_package() {
    let facade = "\
[package]
name = \"facade\"
[dependencies]
riode = { package = \"inner\", path = \"../inner\" }
";
    let found = violations_of(
        "renamed",
        &[
            ("crates/facade/Cargo.toml", facade),
            ("crates/inner/Cargo.toml", INNER_OPTS_OUT),
            ("crates/core/Cargo.toml", CORE),
        ],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("riode -> inner"), "{found:?}");
}

/// The helpers below are exercised through the public entry point above; kept explicit so an unused
/// import never hides a rule that stopped walking something.
#[test]
fn the_walker_reads_every_manifest_once() {
    let root = tree(
        "walk",
        &[
            ("crates/facade/Cargo.toml", FACADE),
            ("crates/inner/Cargo.toml", INNER_OPTS_OUT),
        ],
    );
    let members: BTreeMap<String, Member> = workspace_members(&root, &config("crates/facade/Cargo.toml"));
    assert_eq!(members.len(), 2);
    let source = std::fs::read_to_string(root.join("crates/inner/Cargo.toml")).expect("read");
    let manifest = source.parse::<DocumentMut>().expect("parse");
    assert!(declares_default(&manifest));
    assert_eq!(members["inner"].path, root.join("crates/inner/Cargo.toml"));
    assert!(Path::new(&members["inner"].path).is_file());
    let _ = std::fs::remove_dir_all(root);
}
