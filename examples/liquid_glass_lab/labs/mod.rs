// Responsibility: The four converted upstream glass stages, one inline composite stage
// each, plus their shared uniform-lane writer.

pub mod android;
pub mod kit;
pub mod mac26;
pub mod mac27;

pub use android::LabAndroid;
pub use kit::LabKit;
pub use mac26::LabMac26;
pub use mac27::LabMac27;

use riode::foundation::Geo;

/// Packs whole `vec4` lanes in declaration order.
///
/// The composite wire carries whole `vec4`s only, so every converted uniform block is
/// reflowed into lanes here; the WGSL struct field order is the lane order.
pub(super) fn write_lanes(buffer: &mut [u8], lanes: &[[f32; 4]]) {
    for (index, lane) in lanes.iter().enumerate() {
        for (axis, value) in lane.iter().enumerate() {
            let at = (index * 4 + axis) * 4;
            buffer[at..at + 4].copy_from_slice(&value.to_ne_bytes());
        }
    }
}

/// The element's half extents, logical px. `Geo` carries no DPR, so every converted
/// shader scales its lengths by `ElementGeo.dpr` itself.
pub(super) fn half_extents(geo: &Geo) -> [f32; 2] {
    [geo.width() * 0.5, geo.height() * 0.5]
}

/// The tightest corner radius: the conversions that model one radius take the sharpest.
pub(super) fn tightest_corner(geo: &Geo) -> f32 {
    geo.corners.iter().copied().fold(f32::INFINITY, f32::min)
}
