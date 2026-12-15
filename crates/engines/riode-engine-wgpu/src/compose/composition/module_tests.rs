// Responsibility: Pins the values the generated module constants are derived from.

use super::{Lane, ELEMENT_GEO_LANES, SURFACE_VERTICES};

/// The emitted block carries the host's derived sigma.
///
/// This used to guard a literal in two places. The number is now generated into the module
/// from `capture::CAPTURE_SIGMA`, so the check is that the generation still runs -- and that
/// the value it emits is one a level can be read at all: a level holding under sigma 1.5 of
/// its own texels reconstructs as its grid, which is what `frost 20` drew.
#[test]
fn the_lod_block_carries_the_derived_sigma() {
    let block = super::prelude::lod_block();
    assert!(
        block.contains(&format!(
            "const CAPTURE_SIGMA: f32 = {};",
            super::CAPTURE_SIGMA
        )),
        "the lod block must declare CAPTURE_SIGMA as {}",
        super::CAPTURE_SIGMA
    );
    assert!(
        super::level_sigma_in_texels() >= 1.5,
        "a capture level holds sigma {} of its own texels: a single-tap read draws the \
         level's grid instead of a blur",
        super::level_sigma_in_texels()
    );
}

/// The level map converts through the capture's grid, not only through its sigma.
///
/// A pass states its radius in device px and the chain doubles in *capture texels*, so the two
/// only agree when the capture is one texel per device pixel. A capture under a parent that
/// declared a resolution sits on that parent's grid, and without the ratio every level index
/// would be off by `log2(ratio)` -- a `0.5x` parent would blur everything twice as wide. The
/// engine converts the same way for the levels it allocates (`capture_mips`); this pins the
/// shader half of that seam, because the two are the only places the conversion is made.
#[test]
fn the_level_map_scales_by_the_capture_ratio() {
    let block = super::prelude::lod_block();
    assert!(
        block.contains("max(geo.capture_ratio, 1e-6)"),
        "blur_lod must convert a device-px radius into capture texels through \
         `geo.capture_ratio`; a chain built on a resolved capture otherwise lands \
         log2(ratio) levels away from the one the pass asked for"
    );
}

/// The quad's vertex count is one fact in two places: the shader's corner array, and the draw the
/// engine issues over it.
///
/// This is the shader's half. The engine's half is `pass.draw(0..SURFACE_VERTICES, ..)`, which is
/// why the number is a published constant rather than two literals — a mismatch is a malformed
/// draw whose symptom is a wrong shape, and WGSL answers an out-of-bounds `vertex_index` with
/// garbage instead of failing.
#[test]
fn the_surface_quad_declares_its_vertex_count_once() {
    // Both lanes: the corner table is one text, and a second copy of it is what this pins.
    for lane in [Lane::One, Lane::Instances] {
        let source = super::surface::surface_vertex(lane);
        assert_quad_declares_its_vertex_count(&source);
    }
}

/// The shader half of the vertex count, for one lane's module.
fn assert_quad_declares_its_vertex_count(source: &str) {
    let declared = source
        .split("array<vec2<f32>, ")
        .nth(1)
        .map(|rest| {
            rest.trim_start()
                .chars()
                .take_while(char::is_ascii_digit)
                .collect()
        })
        .and_then(|count: String| count.parse::<u32>().ok())
        .expect("the corner array declares its length");
    assert_eq!(declared, SURFACE_VERTICES);
    let corners = source.matches("vec2<f32>(").count() as u32;
    assert_eq!(
        corners, SURFACE_VERTICES,
        "the array's length and the corners it lists are the same count"
    );
}

#[test]
fn element_geo_lane_count_matches_the_declared_struct() {
    let prelude = super::prelude::PAYLOAD;
    let start = prelude
        .find("struct ElementGeo")
        .expect("ElementGeo declared");
    let end = start + prelude[start..].find("};").expect("struct closed");
    let lanes = prelude[start..end]
        .lines()
        .filter(|line| line.contains(": f32,"))
        .count();
    assert_eq!(lanes, ELEMENT_GEO_LANES);
}

/// The boundary policy is a declaration, not a suggestion: every capture read in a composed module
/// goes through one helper, so there is no second path to forget.
///
/// The failure this pins is the quiet one — a new read added with its own `clamp(uv, 0, 1)` looks
/// right, renders right on the default policy, and silently ignores what the paint declared.
#[test]
fn every_capture_read_honours_the_declared_boundary() {
    let prelude = super::prelude::PAYLOAD;
    for helper in ["fn boundary_uv", "fn boundary_covers"] {
        assert!(
            prelude.contains(helper),
            "the composed prelude must declare `{helper}`: it is what turns the declared \
             boundary into where an outside read lands and whether it contributes"
        );
    }

    let blur = super::prelude::blur_block();
    assert!(
        blur.contains("fn sample_backdrop"),
        "the blur block must route reads through `sample_backdrop`"
    );
    assert!(
        !blur.contains("clamp(uv"),
        "a backdrop read clamps its own uv: the declared boundary policy is ignored there"
    );
    assert!(
        blur.matches("sample_backdrop(").count() >= 6,
        "every read in the blur block goes through the helper"
    );

    for (name, block) in [
        ("SURFACE_BACKDROP", super::surface::SURFACE_BACKDROP),
        ("COMPOSITE_PROLOGUE", super::prelude::COMPOSITE_PROLOGUE),
    ] {
        assert!(
            block.contains("sample_backdrop("),
            "{name} reads the capture without going through the boundary policy"
        );
        assert!(
            !block.contains("clamp(capture_uv"),
            "{name} still clamps its capture read itself"
        );
    }
}
