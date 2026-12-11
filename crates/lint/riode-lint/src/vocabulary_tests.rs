// Responsibility: Verifies the paint-family and one-editor-per-spelling-family rules.

use super::inspect;
use crate::{Config, SpellingEditor};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn tree(files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "riode-lint-vocabulary-{}-{}",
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

fn paint_config() -> Config {
    Config {
        paint_family_roots: vec!["crates/core/riode-core/src".to_owned()],
        paint_families: ["Shadow", "Stroke", "Glass", "Gradient"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        ..Config::default()
    }
}

#[test]
fn a_family_declared_as_a_type_in_the_neutral_core_is_refused() {
    let root = tree(&[(
        "crates/core/riode-core/src/foundation/shadow.rs",
        "// Responsibility: a leak.\n\npub struct Shadow {\n    pub blur: f32,\n}\n",
    )]);
    let found: Vec<_> = inspect(&root, &paint_config()).into_iter().collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "paint-family");
    assert!(found[0].1.contains("declares `Shadow`"), "{}", found[0].1);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_mechanism_and_a_verb_are_not_families() {
    // `Mask` is core's coverage algebra and `stroke_triangles` is a geometry verb: neither is a
    // family, and a rule that flagged prose would force a rename that buys nothing.
    let root = tree(&[(
        "crates/core/riode-core/src/foundation/mask.rs",
        "// Responsibility: Stroke tessellation of a mask.\n\npub struct Mask {\n    stages: usize,\n}\n\npub enum MaskOp {\n    Set,\n}\n\npub fn stroke_triangles(width: f32) -> f32 {\n    width\n}\n",
    )]);
    assert!(inspect(&root, &paint_config()).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_family_spelled_in_a_field_or_a_comment_is_not_a_declaration() {
    let root = tree(&[(
        "crates/core/riode-core/src/foundation/layer_paint.rs",
        "// Responsibility: Stroke and Shadow offsets.\n\npub struct LayerPaint {\n    pub shadow: f32,\n    pub stroke: f32,\n}\n",
    )]);
    assert!(inspect(&root, &paint_config()).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

fn editors() -> Config {
    Config {
        spelling_editors: vec![
            SpellingEditor {
                path: "crates/core/grammar/src".to_owned(),
                name: "riode-grammar".to_owned(),
            },
            SpellingEditor {
                path: "crates/primitives/grammar/src".to_owned(),
                name: "riode-primitives/grammar".to_owned(),
            },
        ],
        ..Config::default()
    }
}

#[test]
fn two_disjoint_grammars_are_accepted() {
    let root = tree(&[
        (
            "crates/core/grammar/src/colour.rs",
            "// Responsibility: colour.\n",
        ),
        (
            "crates/primitives/grammar/src/paint.rs",
            "// Responsibility: paint.\n",
        ),
    ]);
    assert!(inspect(&root, &editors()).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn one_family_under_two_editors_is_refused() {
    let root = tree(&[
        (
            "crates/core/grammar/src/shadow.rs",
            "// Responsibility: shadow.\n",
        ),
        (
            "crates/primitives/grammar/src/shadow.rs",
            "// Responsibility: shadow again.\n",
        ),
    ]);
    let found: Vec<_> = inspect(&root, &editors()).into_iter().collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "spelling-editor");
    assert!(
        found[0].1.contains("riode-grammar") && found[0].1.contains("riode-primitives/grammar"),
        "the message names both editors: {}",
        found[0].1
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_test_module_does_not_count_as_a_second_editor() {
    let root = tree(&[
        (
            "crates/core/grammar/src/colour.rs",
            "// Responsibility: colour.\n",
        ),
        (
            "crates/core/grammar/src/colour_tests.rs",
            "// Responsibility: colour tests.\n",
        ),
        (
            "crates/primitives/grammar/src/paint.rs",
            "// Responsibility: paint.\n",
        ),
    ]);
    assert!(inspect(&root, &editors()).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}
