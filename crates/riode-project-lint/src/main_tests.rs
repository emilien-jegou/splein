// Responsibility: Protects the workspace preset's architectural dependency boundaries.

use super::riode_preset;

#[test]
fn asset_integration_edges_stay_out_of_core_and_elements() {
    let rules = riode_preset().forbidden_manifest_dependencies;
    for (manifest, dependency) in [
        ("crates/core/riode-core/Cargo.toml", "maio-core"),
        ("crates/core/riode-elements/Cargo.toml", "maio"),
        ("crates/core/riode-elements/Cargo.toml", "maio-core"),
        ("crates/core/riode-elements/Cargo.toml", "maio-compiler"),
        ("crates/core/riode-elements/Cargo.toml", "image"),
    ] {
        assert!(
            rules
                .iter()
                .any(|rule| rule.manifest == manifest && rule.dependency == dependency),
            "missing dependency boundary: {manifest} -> {dependency}"
        );
    }
}
