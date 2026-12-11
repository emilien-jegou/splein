// Responsibility: Protects the workspace preset's architectural dependency boundaries.

use super::riode_preset;

#[test]
fn asset_integration_edges_stay_out_of_core() {
    let rules = riode_preset().forbidden_manifest_dependencies;
    for dependency in ["maio", "maio-core", "maio-compiler", "image"] {
        let manifest = "crates/core/riode-core/Cargo.toml";
        assert!(
            rules
                .iter()
                .any(|rule| rule.manifest == manifest && rule.dependency == dependency),
            "missing dependency boundary: {manifest} -> {dependency}"
        );
    }
}

#[test]
fn the_lint_preset_names_manifests_that_exist() {
    // A rule keyed by a path that no longer exists is a gate that guards nothing, and it reads as
    // coverage. The preset kept four rules naming `crates/core/riode-elements/` after C1 dissolved
    // that crate, and nothing noticed.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    for rule in riode_preset().forbidden_manifest_dependencies {
        assert!(
            root.join(&rule.manifest).is_file(),
            "dependency boundary names a manifest that is not there: {}",
            rule.manifest
        );
    }
}
