// Responsibility: The device limits Riode asks for, and the one requirement it refuses to start
// without meeting.

use crate::glyph::atlas::page::shelf::ATLAS_SIZE;

/// The limits Riode requests of a device: wgpu's downlevel defaults, widened to whatever the
/// adapter can do with the resolution-dependent family.
///
/// Downlevel defaults are the floor because weak integrated GPUs are the case that breaks first, and
/// `using_resolution` takes the resolution-dependent limits from the adapter as they are — up or
/// down. Down is why [`atlas_fits`] exists: an adapter whose largest texture is smaller than the
/// glyph atlas yields limits that `request_device` accepts happily, and the invalid texture would be
/// created later, at the first glyph.
pub(crate) fn requested(adapter: wgpu::Limits) -> wgpu::Limits {
    wgpu::Limits::downlevel_defaults().using_resolution(adapter)
}

/// Why the glyph atlas needs a texture side, checked before one is created.
///
/// `ATLAS_SIZE` is a constant because the page's shelf packing, its staging buffer and every upload
/// extent speak in that same number. On an adapter whose largest texture is smaller, `request_device`
/// would either refuse the limits or accept them and leave the first glyph to create an invalid
/// texture — so the requirement is stated here, with both numbers, and the start fails naming the
/// constant to lower.
pub(crate) fn atlas_fits(max_texture_dimension_2d: u32) -> Result<(), String> {
    if max_texture_dimension_2d >= ATLAS_SIZE {
        return Ok(());
    }
    Err(format!(
        "riode: this adapter's largest texture is {max_texture_dimension_2d} px and the glyph atlas \
         page needs {ATLAS_SIZE} px; the atlas texture would be refused at the first glyph. Lower \
         `ATLAS_SIZE` in `glyph/atlas/page/shelf.rs` to run on this GPU."
    ))
}

#[cfg(test)]
#[path = "device_limits_tests.rs"]
mod device_limits_tests;
