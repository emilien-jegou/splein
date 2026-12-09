// Responsibility: Copies between a composite's host target and a retained slot, clamped to both.

use super::host::CompositeHost;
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

    /// The retained end of a copy: the region's own grid, and however many texels the slot holds.
    ///
    /// A slot is storage. It knows how many texels it holds and nothing about where they belong, so
    /// the grid comes from the region the copy was planned for and never from the slot's stored
    /// origin. That is the difference between refreshing a placement and having none to refresh: a
    /// stale grid is not corrected here, it is unrepresentable, because there is no second copy of
    /// the value for this calculation to disagree with.
    fn of_slot(region: ResolvedRect, texels: (u32, u32)) -> Self {
        Self {
            origin: grid_origin(region),
            texels,
        }
    }

    /// The same grid with no bound on how many texels it holds — what the frame *needs*, before a
    /// slot is asked whether it can hold it.
    fn unbounded(region: ResolvedRect) -> Self {
        Self {
            origin: grid_origin(region),
            texels: (u32::MAX, u32::MAX),
        }
    }
}

/// The region on the texel grid, and the device-space position of its (0,0) texel.
///
/// One rounding for both, so the two ends of a copy cannot disagree at a fractional edge.
fn grid_origin(region: ResolvedRect) -> Point {
    let snapped = region.snapped_to_texels();
    Point::new(snapped.x, snapped.y)
}

/// Where a copy starts in each end and how much of it fits, or `None` when nothing does.
///
/// The interval is clipped in **device space** before either end is asked for an offset. Clamping
/// each end's offset instead is the shape that let a region starting left of its host be read one
/// column out: a negative offset saturates to zero, which *moves* what is copied instead of
/// shortening it. Here the offsets are non-negative by construction and the size is the interval's.
///
/// Clamping matters: a layer region can run past a region-sized parent, and asking wgpu for a copy
/// that does not fit is a validation error rather than a clipped copy. Both directions of the
/// retained copy are this one calculation, which is why the clamped size cannot differ between
/// them — and why admission can ask the same function whether a restore would land.
fn plan(region: ResolvedRect, from: CopyBounds, to: CopyBounds) -> Option<Plan> {
    // One rounding, so the two ends and the size cannot disagree at a fractional edge.
    let region = region.snapped_to_texels();
    let (mut x0, mut y0) = (region.x, region.y);
    let (mut x1, mut y1) = (region.right(), region.bottom());
    for end in [from, to] {
        x0 = x0.max(end.origin.x);
        y0 = y0.max(end.origin.y);
        x1 = x1.min(end.origin.x + end.texels.0 as f32);
        y1 = y1.min(end.origin.y + end.texels.1 as f32);
    }
    let extent = (
        texel::offset(x1 - x0, Rounding::Floor),
        texel::offset(y1 - y0, Rounding::Floor),
    );
    if extent.0 == 0 || extent.1 == 0 {
        return None;
    }
    Some(Plan {
        source: start(from, x0, y0),
        destination: start(to, x0, y0),
        extent,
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

/// Where `(x0, y0)` sits inside one end, in that end's texels.
///
/// Non-negative because `plan` clipped the interval to this end's bounds first; it still floors, so
/// a host whose origin is fractional keeps its own grid.
fn start(end: CopyBounds, x0: f32, y0: f32) -> (u32, u32) {
    (
        texel::offset(x0 - end.origin.x, Rounding::Floor),
        texel::offset(y0 - end.origin.y, Rounding::Floor),
    )
}

/// How much of `region` a copy between `host` and `slot` would move, or `None` when none of it fits.
pub(crate) fn copy_extent(
    region: ResolvedRect,
    host: &CompositeHost<'_>,
    slot: &LayerSlot,
) -> Option<(u32, u32)> {
    plan(
        region,
        CopyBounds::of_host(host),
        CopyBounds::of_slot(region, (slot.width, slot.height)),
    )
        .map(|plan| plan.extent)
}

/// How much of `region` the frame needs: the copy an unbounded slot would take.
///
/// Admission compares this against [`copy_extent`]. Equal means the slot holds everything on
/// screen; smaller means the restore would leave a band of the region as it was — the difference
/// between "restored" and "restored the part that fit", which is the question a hit test asking
/// only for a positive extent was not asking.
pub(crate) fn required_extent(region: ResolvedRect, host: &CompositeHost<'_>) -> Option<(u32, u32)> {
    plan(region, CopyBounds::of_host(host), CopyBounds::unbounded(region))
        .map(|plan| plan.extent)
}

/// Copies `region` (device space) from a host into a slot, clamped to both.
///
/// Answers how much it moved: a store that only reached part of the region holds only that part,
/// and the entry has to say so rather than claim the rect it was asked for.
pub(crate) fn copy_region(
    encoder: &mut wgpu::CommandEncoder,
    host: &CompositeHost<'_>,
    to: &LayerSlot,
    region: ResolvedRect,
) -> Option<(u32, u32)> {
    let (host_bounds, slot_bounds) = (CopyBounds::of_host(host), CopyBounds::of_slot(region, (to.width, to.height)));
    let plan = plan(region, host_bounds, slot_bounds)?;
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
    Some(plan.extent)
}

/// Copies `region` (device space) from a slot back into its host, clamped to both.
///
/// Answers how much of the region it moved, so a caller can say whether the restore *landed*
/// rather than assuming a copy that was issued reached what the frame needed.
pub(crate) fn copy_back(
    encoder: &mut wgpu::CommandEncoder,
    from: &LayerSlot,
    host: &CompositeHost<'_>,
    region: ResolvedRect,
) -> Option<(u32, u32)> {
    let (slot_bounds, host_bounds) = (CopyBounds::of_slot(region, (from.width, from.height)), CopyBounds::of_host(host));
    let plan = plan(region, slot_bounds, host_bounds)?;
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
    Some(plan.extent)
}

#[cfg(test)]
#[path = "copies/tests.rs"]
mod tests;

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
