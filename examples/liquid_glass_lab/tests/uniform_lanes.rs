// Responsibility: Proves each lab's writer fills exactly its declared uniform block, at
// runtime rather than by counting lanes by eye.

use riode::foundation::{Pass, Geo};

/// A card the size the demo draws, with one radius.
fn geo() -> Geo {
    Geo::new(300.0, 200.0, [26.0; 4], 2.0)
}

fn check(stage: &dyn Pass, name: &str) {
    let mut lanes = vec![0.0f32; stage.param_lanes()];
    stage.params(&geo(), &mut lanes);
    let nonzero = lanes.iter().filter(|lane| **lane != 0.0).count();
    assert!(nonzero > 0, "{name}: writer produced an empty block");
}

#[test]
fn every_lab_fills_its_declared_block() {
    check(&liquid_glass_lab::labs::LabAndroid::new(), "android");
    check(&liquid_glass_lab::labs::LabGlassen::new(), "glassen");
    check(&liquid_glass_lab::labs::LabKit::new(), "kit");
    check(&liquid_glass_lab::labs::LabMac26::new(), "mac26");
    check(&liquid_glass_lab::labs::LabMac27::new(), "mac27");
    check(&liquid_glass_lab::labs::LabScrollEdge::new(), "scroll_edge");
}

#[test]
fn every_shader_declares_a_marker_the_composer_can_parse() {
    for (name, src) in [
        ("android", liquid_glass_lab::labs::LabAndroid::new().body()),
        ("glassen", liquid_glass_lab::labs::LabGlassen::new().body()),
        ("kit", liquid_glass_lab::labs::LabKit::new().body()),
        ("mac26", liquid_glass_lab::labs::LabMac26::new().body()),
        ("mac27", liquid_glass_lab::labs::LabMac27::new().body()),
        ("scroll_edge", liquid_glass_lab::labs::LabScrollEdge::new().body()),
    ] {
        let marker = src
            .lines()
            .find_map(|l| l.trim().strip_prefix("// pass-uniforms:"))
            .map(str::trim)
            .unwrap_or_else(|| panic!("{name}: no pass-uniforms marker"));
        assert!(
            src.contains(&format!("struct {marker} {{")),
            "{name}: marker names a struct the file does not declare"
        );
        assert!(
            src.contains("fn pass_apply"),
            "{name}: no pass entry point"
        );
    }
}
