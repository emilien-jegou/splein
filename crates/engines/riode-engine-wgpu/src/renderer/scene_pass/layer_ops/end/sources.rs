// Responsibility: The two textures one composite reads: the layer's content and its snapshot.

use super::super::super::imports::{
    texel, CaptureRect, LayerPool, LayerSlot, LayerTarget, OpenLayer, Rounding,
};

/// The layer content a composite reads, and the capture it samples.
pub(super) struct CompositeSources<'a> {
    pub(super) layer: &'a LayerSlot,
    pub(super) capture: &'a wgpu::TextureView,
    pub(super) rect: CaptureRect,
}

/// A `&LayerPool`-shaped helper rather than a method: the composite draws with the layer
/// pool's views *and* with `&mut materials`, and borrowing the executor whole would alias.
pub(super) fn sources<'a>(
    layers: &'a LayerPool,
    open: &OpenLayer,
    child: LayerTarget,
) -> Option<CompositeSources<'a>> {
    let layer = layers.content_slot(open)?;
    // Use the snapshot this layer actually owns. Deriving it as `slot + 1` let a
    // nested layer overwrite the parent's copy.
    let capture = open.backdrop.and_then(|slot| layers.backdrop(slot));
    Some(CompositeSources {
        layer,
        capture: capture.map_or(&layer.view, |slot| &slot.view),
        // Device space in both arms: the child's own extent when it holds no snapshot, the
        // snapshot's when it does -- a snapshot of a resolved parent covers its rect in fewer
        // texels, and what a pass needs is the rect.
        rect: capture.map_or_else(
            || CaptureRect {
                origin: child.origin,
                extent: (
                    texel::offset(child.device_width, Rounding::Ceil),
                    texel::offset(child.device_height, Rounding::Ceil),
                ),
                ratio: child.resolution(),
            },
            |slot| CaptureRect {
                origin: slot.origin,
                extent: (
                    texel::offset(slot.device_extent.0, Rounding::Ceil),
                    texel::offset(slot.device_extent.1, Rounding::Ceil),
                ),
                ratio: slot.resolution(),
            },
        ),
    })
}
