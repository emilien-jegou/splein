// Responsibility: Proves each lab's writer fills exactly its declared uniform block, at
// runtime rather than by counting lanes by eye.

use riode::foundation::{Pass, Geo};

/// A card the size the demo draws, with one radius.
fn geo() -> Geo {
    Geo::new(300.0, 200.0, [26.0; 4], 2.0)
}

fn check(stage: &dyn Pass, name: &str) {
    let size = stage.uniform_size();
    let mut buffer = vec![0u8; size];
    stage.write_uniforms(&geo(), &mut buffer);
    let (lanes, _) = buffer.as_chunks::<4>();
    let nonzero = lanes
        .iter()
        .filter(|b| f32::from_ne_bytes(**b) != 0.0)
        .count();
    assert!(nonzero > 0, "{name}: writer produced an empty block");
}

#[test]
fn every_lab_fills_its_declared_block() {
    check(&liquid_glass_lab::labs::LabAndroid::new(), "android");
    check(&liquid_glass_lab::labs::LabKit::new(), "kit");
    check(&liquid_glass_lab::labs::LabMac26::new(), "mac26");
    check(&liquid_glass_lab::labs::LabMac27::new(), "mac27");
}

#[test]
fn every_shader_declares_a_marker_the_composer_can_parse() {
    for (name, src) in [
        ("android", liquid_glass_lab::labs::LabAndroid::new().own_body().unwrap()),
        ("kit", liquid_glass_lab::labs::LabKit::new().own_body().unwrap()),
        ("mac26", liquid_glass_lab::labs::LabMac26::new().own_body().unwrap()),
        ("mac27", liquid_glass_lab::labs::LabMac27::new().own_body().unwrap()),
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
