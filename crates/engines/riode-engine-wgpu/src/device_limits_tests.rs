// Responsibility: Tests for the device limits — the atlas requirement, and that the request never
// narrows below what the atlas needs.

use super::{atlas_fits, requested};
use crate::glyph::atlas::page::shelf::ATLAS_SIZE;

/// An adapter too small for the atlas fails the start with both numbers named, and one that fits
/// passes. The boundary is the constant, not a copy of it.
#[test]
fn the_atlas_requirement_names_both_numbers() {
    assert!(atlas_fits(ATLAS_SIZE).is_ok(), "the boundary itself fits");
    assert!(atlas_fits(16_384).is_ok(), "and anything larger");

    let half = atlas_fits(ATLAS_SIZE / 2).expect_err("half a page does not fit");
    assert!(
        half.contains(&(ATLAS_SIZE / 2).to_string()) && half.contains(&ATLAS_SIZE.to_string()),
        "the failure names the adapter's size and the one needed: {half}"
    );
    assert!(
        half.contains("ATLAS_SIZE"),
        "and names the constant to lower: {half}"
    );
}

/// The request follows the adapter in both directions, which is why the atlas requirement is checked
/// on its own: a small adapter yields limits the device accepts, so nothing downstream would refuse
/// the atlas texture until the first glyph asked for it.
#[test]
fn the_request_follows_the_adapter_and_the_atlas_check_covers_the_gap() {
    let wide = requested(wgpu::Limits {
        max_texture_dimension_2d: 16_384,
        ..wgpu::Limits::downlevel_defaults()
    });
    assert_eq!(
        wide.max_texture_dimension_2d, 16_384,
        "an adapter above the default is used in full"
    );

    let narrow = requested(wgpu::Limits {
        max_texture_dimension_2d: 512,
        ..wgpu::Limits::downlevel_defaults()
    });
    assert_eq!(
        narrow.max_texture_dimension_2d, 512,
        "the request takes the adapter's word for it"
    );
    assert!(
        atlas_fits(narrow.max_texture_dimension_2d).is_err(),
        "and the atlas check is the thing that refuses the device"
    );
}
