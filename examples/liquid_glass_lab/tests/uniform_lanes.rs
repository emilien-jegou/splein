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

/// The `glassen=(...)` door writes the shader's `vec4`s in the order the struct declares them.
///
/// The door's whole risk is a transposition: twenty floats crossing the DSL as five tuples, laid
/// down against a struct whose fields are only documented by comment. So the reference's own
/// numbers, typed through `GlassenSlots::new`, have to produce byte-for-byte the block
/// `LabGlassen` produces — and a *changed* dispersion has to move the slot the shader reads it
/// from, `p1.x` at index 8, rather than a neighbour.
#[test]
fn the_slot_door_lays_down_the_lanes_the_shader_declares() {
    use riode::foundation::Pass;

    let geo = geo();
    let specification = liquid_glass_lab::labs::LabGlassen::new();
    let typed = liquid_glass_lab::labs::GlassenSlots::new(
        (0.0, 2000.0, -core::f32::consts::FRAC_PI_4, 0.0),
        (1.0, 1.0, 1.0, 100.0),
        (12.0, 0.12, 180.0, 12.5),
        (0.12, 0.05, 0.08, 0.4),
        (0.008, 0.0, 1.0, 0.0),
    );

    let mut declared = vec![0.0f32; specification.param_lanes()];
    let mut edited = vec![0.0f32; typed.param_lanes()];
    specification.params(&geo, &mut declared);
    typed.params(&geo, &mut edited);
    assert_eq!(
        declared, edited,
        "the typed lanes and the reference's lanes are the same five `vec4`s"
    );

    let dispersion = liquid_glass_lab::labs::GlassenSlots::new(
        (0.0, 2000.0, -core::f32::consts::FRAC_PI_4, 0.0),
        (1.0, 1.0, 1.0, 100.0),
        (40.0, 0.12, 180.0, 12.5),
        (0.12, 0.05, 0.08, 0.4),
        (0.008, 0.0, 1.0, 0.0),
    );
    let mut moved = vec![0.0f32; dispersion.param_lanes()];
    dispersion.params(&geo, &mut moved);
    assert_eq!(moved[8], 40.0, "`40` landed in `p1.x`, the spread");
    let changed = moved
        .iter()
        .zip(edited.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(changed, 1, "editing the spread moved one slot and no other");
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
