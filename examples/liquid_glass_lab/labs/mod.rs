// Responsibility: The six converted upstream glass stages — five lens optics and Apple's
// variable blur — one inline composite stage each, plus their shared uniform-lane writer.

pub mod android;
pub mod glassen;
pub mod kit;
pub mod mac26;
pub mod mac27;
pub mod scroll_edge;

pub use android::LabAndroid;
pub use glassen::{GlassenSettings, GlassenSlots, LabGlassen};
pub use kit::LabKit;
pub use mac26::LabMac26;
pub use mac27::LabMac27;
pub use scroll_edge::LabScrollEdge;

use riode::foundation::Geo;

/// Writes whole `vec4` lanes in declaration order.
///
/// The converted shaders model their parameters as `vec4`s; the WGSL struct field order is the
/// order they are laid down in.
pub(super) fn write_lanes(target: &mut [f32], lanes: &[[f32; 4]]) {
    for (index, lane) in lanes.iter().enumerate() {
        for (axis, value) in lane.iter().enumerate() {
            if let Some(slot) = target.get_mut(index * 4 + axis) {
                *slot = *value;
            }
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
