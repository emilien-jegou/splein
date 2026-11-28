// Responsibility: Pins the values the generated module constants are derived from.

use super::ELEMENT_GEO_LANES;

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
        block.contains(&format!("const CAPTURE_SIGMA: f32 = {};", super::CAPTURE_SIGMA)),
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

#[test]
fn element_geo_lane_count_matches_the_declared_struct() {
    let prelude = super::prelude::PAYLOAD;
    let start = prelude.find("struct ElementGeo").expect("ElementGeo declared");
    let end = start + prelude[start..].find("};").expect("struct closed");
    let lanes = prelude[start..end].lines().filter(|line| line.contains(": f32,")).count();
    assert_eq!(lanes, ELEMENT_GEO_LANES);
}
