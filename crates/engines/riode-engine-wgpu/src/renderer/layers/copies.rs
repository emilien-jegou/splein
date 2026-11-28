// Responsibility: Copies between a composite's host target and a retained slot, clamped to both.

use super::retained::CompositeHost;
use super::*;

/// Copies `region` (device space) from a host into a slot, clamped to both.
///
/// Clamping matters: a layer region can run past a region-sized parent, and asking wgpu for a
/// copy that does not fit is a validation error rather than a clipped copy.
pub(crate) fn copy_region(
    encoder: &mut wgpu::CommandEncoder,
    host: &CompositeHost<'_>,
    to: &LayerSlot,
    region: ResolvedRect,
) {
    // One rounding, so the two ends and the slot size cannot disagree at a fractional edge.
    let region = region.snapped_to_texels();
    let sx = (region.x - host.origin.x).max(0.0) as u32;
    let sy = (region.y - host.origin.y).max(0.0) as u32;
    let dx = (region.x - to.origin.x).max(0.0) as u32;
    let dy = (region.y - to.origin.y).max(0.0) as u32;
    let width = (region.width.max(0.0) as u32)
        .min(to.width.saturating_sub(dx))
        .min(host.extent.0.saturating_sub(sx));
    let height = (region.height.max(0.0) as u32)
        .min(to.height.saturating_sub(dy))
        .min(host.extent.1.saturating_sub(sy));
    if width == 0 || height == 0 {
        return;
    }
    copy_texture(
        encoder,
        CopyEnd {
            texture: host.texture,
            at: (sx, sy),
        },
        CopyEnd {
            texture: &to.texture,
            at: (dx, dy),
        },
        (width, height),
    );
}

/// Copies `region` (device space) from a slot back into its host, clamped to both.
pub(crate) fn copy_back(
    encoder: &mut wgpu::CommandEncoder,
    from: &LayerSlot,
    host: &CompositeHost<'_>,
    region: ResolvedRect,
) {
    // One rounding, so the two ends and the slot size cannot disagree at a fractional edge.
    let region = region.snapped_to_texels();
    let sx = (region.x - from.origin.x).max(0.0) as u32;
    let sy = (region.y - from.origin.y).max(0.0) as u32;
    let dx = (region.x - host.origin.x).max(0.0) as u32;
    let dy = (region.y - host.origin.y).max(0.0) as u32;
    let width = (region.width.max(0.0) as u32)
        .min(from.width.saturating_sub(sx))
        .min(host.extent.0.saturating_sub(dx));
    let height = (region.height.max(0.0) as u32)
        .min(from.height.saturating_sub(sy))
        .min(host.extent.1.saturating_sub(dy));
    if width == 0 || height == 0 {
        return;
    }
    copy_texture(
        encoder,
        CopyEnd {
            texture: &from.texture,
            at: (sx, sy),
        },
        CopyEnd {
            texture: host.texture,
            at: (dx, dy),
        },
        (width, height),
    );
}

/// One end of a copy: which texture, and the texel it starts at.
#[derive(Clone, Copy)]
struct CopyEnd<'a> {
    texture: &'a wgpu::Texture,
    at: (u32, u32),
}

/// One texel-aligned texture-to-texture copy. Both directions are the same call with the two
/// ends swapped, so the clamping above is written once per direction and the copy once.
fn copy_texture(
    encoder: &mut wgpu::CommandEncoder,
    from: CopyEnd<'_>,
    to: CopyEnd<'_>,
    extent: (u32, u32),
) {
    encoder.copy_texture_to_texture(
        wgpu::TexelCopyTextureInfo {
            texture: from.texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: from.at.0,
                y: from.at.1,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyTextureInfo {
            texture: to.texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: to.at.0,
                y: to.at.1,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::Extent3d {
            width: extent.0,
            height: extent.1,
            depth_or_array_layers: 1,
        },
    );
}
