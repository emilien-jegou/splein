// Responsibility: Copies between a composite's host target and a retained slot, clamped to both.

use super::retained::CompositeHost;
use super::*;

/// One end of a copy: where its (0,0) texel is in device space, and how many texels it holds.
///
/// A host and a slot describe themselves differently — a slot knows its own width and height, a
/// host knows the extent of the target it writes — so this is the one shape both are read as.
#[derive(Clone, Copy)]
struct CopyBounds {
    origin: Point,
    texels: (u32, u32),
}

impl CopyBounds {
    fn of_host(host: &CompositeHost<'_>) -> Self {
        Self {
            origin: host.origin,
            texels: host.extent,
        }
    }

    fn of_slot(slot: &LayerSlot) -> Self {
        Self {
            origin: slot.origin,
            texels: (slot.width, slot.height),
        }
    }
}

/// Where a copy starts in each end and how much of it fits, or `None` when nothing does.
///
/// Clamping matters: a layer region can run past a region-sized parent, and asking wgpu for a copy
/// that does not fit is a validation error rather than a clipped copy. Both directions of the
/// retained copy are this one calculation, which is why the clamped size cannot differ between
/// them.
fn plan(region: ResolvedRect, from: CopyBounds, to: CopyBounds) -> Option<Plan> {
    // One rounding, so the two ends and the size cannot disagree at a fractional edge.
    let region = region.snapped_to_texels();
    let (sx, sy) = offset(region, from);
    let (dx, dy) = offset(region, to);
    let width = texel(region.width)
        .min(to.texels.0.saturating_sub(dx))
        .min(from.texels.0.saturating_sub(sx));
    let height = texel(region.height)
        .min(to.texels.1.saturating_sub(dy))
        .min(from.texels.1.saturating_sub(sy));
    (width > 0 && height > 0).then_some(Plan {
        source: (sx, sy),
        destination: (dx, dy),
        extent: (width, height),
    })
}

/// The two ends and the size of one clamped copy.
struct Plan {
    /// The texel the source starts at.
    source: (u32, u32),
    /// The texel the destination starts at.
    destination: (u32, u32),
    /// How much of the region fits in both.
    extent: (u32, u32),
}

/// Where `region` starts inside one end, in that end's texels.
fn offset(region: ResolvedRect, end: CopyBounds) -> (u32, u32) {
    (
        texel(region.x - end.origin.x),
        texel(region.y - end.origin.y),
    )
}

/// A device-space coordinate as a texel count.
///
/// `snapped_to_texels` has already removed the fraction, so this is not a rounding: it is the
/// clamp that makes a coordinate left of the end zero rather than a huge number. `f32` has no
/// fallible conversion into an integer, which is why the cast exists here, once, behind both
/// bounds and with its reason.
fn texel(value: f32) -> u32 {
    if !value.is_finite() {
        return 0;
    }
    let clamped = value.clamp(0.0, 65_535.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=65535 one line up, so the cast is a floor"
    )]
    let whole = clamped as u32;
    whole
}

/// Copies `region` (device space) from a host into a slot, clamped to both.
pub(crate) fn copy_region(
    encoder: &mut wgpu::CommandEncoder,
    host: &CompositeHost<'_>,
    to: &LayerSlot,
    region: ResolvedRect,
) {
    let (host_bounds, slot_bounds) = (CopyBounds::of_host(host), CopyBounds::of_slot(to));
    let Some(plan) = plan(region, host_bounds, slot_bounds) else {
        return;
    };
    copy_texture(
        encoder,
        CopyEnd {
            texture: host.texture,
            at: plan.source,
        },
        CopyEnd {
            texture: &to.texture,
            at: plan.destination,
        },
        plan.extent,
    );
}

/// Copies `region` (device space) from a slot back into its host, clamped to both.
pub(crate) fn copy_back(
    encoder: &mut wgpu::CommandEncoder,
    from: &LayerSlot,
    host: &CompositeHost<'_>,
    region: ResolvedRect,
) {
    let (slot_bounds, host_bounds) = (CopyBounds::of_slot(from), CopyBounds::of_host(host));
    let Some(plan) = plan(region, slot_bounds, host_bounds) else {
        return;
    };
    copy_texture(
        encoder,
        CopyEnd {
            texture: &from.texture,
            at: plan.source,
        },
        CopyEnd {
            texture: host.texture,
            at: plan.destination,
        },
        plan.extent,
    );
}

/// One end of a copy: which texture, and the texel it starts at.
#[derive(Clone, Copy)]
struct CopyEnd<'a> {
    texture: &'a wgpu::Texture,
    at: (u32, u32),
}

/// One texel-aligned texture-to-texture copy. Both directions are the same call with the two
/// ends swapped, so the clamping above is written once and the copy once.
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
