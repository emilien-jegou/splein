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

#[test]
fn element_geo_lane_count_matches_the_declared_struct() {
    let prelude = super::prelude::PAYLOAD;
    let start = prelude.find("struct ElementGeo").expect("ElementGeo declared");
    let end = start + prelude[start..].find("};").expect("struct closed");
    let lanes = prelude[start..end].lines().filter(|line| line.contains(": f32,")).count();
    assert_eq!(lanes, ELEMENT_GEO_LANES);
}
