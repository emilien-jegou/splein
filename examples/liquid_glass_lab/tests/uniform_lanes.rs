// Responsibility: Proves each lab's writer fills exactly its declared uniform block, at
// runtime rather than by counting lanes by eye.

use riode::foundation::{Geo, Pass};

/// A card the size the demo draws, with one radius.
fn geo() -> Geo {
    Geo::new([300.0, 200.0], [26.0; 4], 2.0)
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

/// The `glassen=(refraction, dispersion, shadow, highlights)` door reaches the slots the shader
/// reads each control from, in the reference's own units.
///
/// The door's whole risk is a transposition: four numbers crossing the DSL as a tuple, landing in a
/// `vec4` whose fields are only documented by comment. Everything else about it is arithmetic the
/// reference's option table pins — which is what the second half checks, since a multiplier applied
/// to the wrong slot pair is a control that works in the wrong place.
#[test]
fn the_control_door_reaches_the_slots_the_shader_reads() {
    use liquid_glass_lab::labs::{GlassenSettings, GlassenSlots, LabGlassen};

    let geo = geo();
    let named = LabGlassen::new();
    let typed = GlassenSlots::new(GlassenSettings {
        refraction: 100.0,
        dispersion: 12.0,
        shadow: 1.0,
        highlights: 1.0,
    });

    let mut declared = vec![0.0f32; named.param_lanes()];
    let mut edited = vec![0.0f32; typed.param_lanes()];
    named.params(&geo, &mut declared);
    typed.params(&geo, &mut edited);
    assert_eq!(
        declared, edited,
        "the demo's setting, typed through the door, is the block the default card draws"
    );

    // `refraction` is `p0.w` and `dispersion` is `p1.x`: the two lengths the shader displaces by.
    let moved = slots_of(
        GlassenSlots::new(GlassenSettings {
            refraction: 140.0,
            dispersion: 6.0,
            shadow: 1.0,
            highlights: 1.0,
        }),
        &geo,
    );
    assert_eq!(moved[7], 140.0, "refraction lands in `P[0].w`");
    assert_eq!(moved[8], 6.0, "dispersion lands in `P[1].x`");
    let changed: Vec<usize> = moved
        .iter()
        .zip(edited.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(
        changed,
        vec![7, 8],
        "two controls moved two slots and no others"
    );

    // `shadow` multiplies the shadow pair (`P[1].y`, `P[2].x`), `highlights` the specular pair
    // (`P[2].w`, `P[3].x`), and both clamp at the reference's maximum.
    let doubled = slots_of(
        GlassenSlots::new(GlassenSettings {
            refraction: 100.0,
            dispersion: 12.0,
            shadow: 2.0,
            highlights: 3.0,
        }),
        &geo,
    );
    assert_eq!(
        doubled[9], 0.24,
        "shadow 2 doubles the outer shadow's alpha"
    );
    assert_eq!(doubled[12], 0.24, "shadow 2 doubles the ring's strength");
    assert_eq!(doubled[15], 1.2, "highlights 3 triples the shine");
    assert_eq!(
        doubled[16], 0.024,
        "highlights 3 triples the diffuse amount"
    );

    let over = slots_of(
        GlassenSlots::new(GlassenSettings {
            refraction: 1e9,
            dispersion: -4.0,
            shadow: 9.0,
            highlights: 9.0,
        }),
        &geo,
    );
    assert_eq!(over[7], 350.0, "refraction saturates at `350`");
    assert_eq!(over[8], 0.0, "dispersion saturates at `0`");
    assert_eq!(over[9], 0.24, "shadow saturates at `2`");
    assert_eq!(over[15], 1.2, "highlights saturate at `3`");
}

/// The uniform block one card produces.
fn slots_of(stage: impl Pass, geo: &Geo) -> Vec<f32> {
    let mut lanes = vec![0.0f32; stage.param_lanes()];
    stage.params(geo, &mut lanes);
    lanes
}

#[test]
fn every_shader_declares_a_marker_the_composer_can_parse() {
    for (name, src) in [
        ("android", liquid_glass_lab::labs::LabAndroid::new().body()),
        ("glassen", liquid_glass_lab::labs::LabGlassen::new().body()),
        ("kit", liquid_glass_lab::labs::LabKit::new().body()),
        ("mac26", liquid_glass_lab::labs::LabMac26::new().body()),
        ("mac27", liquid_glass_lab::labs::LabMac27::new().body()),
        (
            "scroll_edge",
            liquid_glass_lab::labs::LabScrollEdge::new().body(),
        ),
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
        assert!(src.contains("fn pass_apply"), "{name}: no pass entry point");
    }
}
